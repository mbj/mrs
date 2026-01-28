use ffmpeg_next as ffmpeg;
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_output, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

/// Buffers cycled through. One is on screen, one may be waiting for the
/// compositor's next repaint, and one is free to draw into.
const BUFFER_COUNT: usize = 3;

/// `wl_shm`'s XRGB8888 is little-endian, so its bytes are B, G, R, X: libav's
/// `bgr0`.
const SHM_FORMAT: wl_shm::Format = wl_shm::Format::Xrgb8888;
const PIXEL_FORMAT: ffmpeg::format::Pixel = ffmpeg::format::Pixel::BGRZ;

/// `wl_output.name` arrived in version 4; without it outputs cannot be matched
/// to the names Sway uses.
const OUTPUT_VERSION: u32 = 4;

const APP_ID: &str = "swaybridge";

pub enum Shown {
    Displayed {
        draw: std::time::Duration,
        commit: std::time::Duration,
    },
    /// Every buffer is still held by the compositor. Dropping the frame keeps
    /// what is on screen as recent as possible; queueing it would not.
    NoFreeBuffer,
    NotConfigured,
}

/// Fullscreen is requested on the output directly, so the compositor places
/// the window itself and nothing has to find it over Sway IPC afterwards.
pub struct Display {
    queue: wayland_client::EventQueue<State>,
    state: State,
    shm: wl_shm::WlShm,
    surface: wl_surface::WlSurface,
    // Held so the window lives as long as this does.
    _xdg_surface: xdg_surface::XdgSurface,
    _toplevel: xdg_toplevel::XdgToplevel,
    buffers: Option<Buffers>,
    scaler: Option<Scaler>,
}

impl Display {
    /// Returns once the compositor has configured the window. Nothing is visible
    /// until the first frame is shown.
    pub fn open(output: &crate::OutputName, title: &str) -> Result<Self, Error> {
        let connection = connect()?;

        let (globals, mut queue) =
            wayland_client::globals::registry_queue_init::<State>(&connection)
                .map_err(Error::Globals)?;

        let handle = queue.handle();

        let compositor: wl_compositor::WlCompositor =
            globals.bind(&handle, 4..=6, ()).map_err(Error::Bind)?;

        let shm: wl_shm::WlShm = globals.bind(&handle, 1..=1, ()).map_err(Error::Bind)?;

        let wm_base: xdg_wm_base::XdgWmBase =
            globals.bind(&handle, 1..=6, ()).map_err(Error::Bind)?;

        let outputs: Vec<wl_output::WlOutput> = globals
            .contents()
            .clone_list()
            .into_iter()
            .filter(|global| global.interface == "wl_output" && global.version >= OUTPUT_VERSION)
            .enumerate()
            .map(|(index, global)| {
                globals
                    .registry()
                    .bind(global.name, OUTPUT_VERSION, &handle, index)
            })
            .collect();

        let mut state = State {
            output_names: vec![None; outputs.len()],
            busy: Vec::new(),
            configured: false,
            configured_size: None,
            closed: false,
            shm_formats: Vec::new(),
        };

        // Each output sends its name in response to the bind, and shm its
        // formats.
        queue.roundtrip(&mut state).map_err(Error::Dispatch)?;

        log::info!("compositor shm formats: {:?}", state.shm_formats);

        let target = state
            .output_names
            .iter()
            .position(|name| name.as_deref() == Some(output.as_str()))
            .ok_or_else(|| Error::OutputNotFound(output.clone()))?;

        let surface = compositor.create_surface(&handle, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &handle, ());
        let toplevel = xdg_surface.get_toplevel(&handle, ());

        toplevel.set_title(title.to_string());
        toplevel.set_app_id(APP_ID.to_string());
        toplevel.set_fullscreen(Some(&outputs[target]));

        // An initial commit without a buffer asks for the first configure.
        surface.commit();

        while !state.configured {
            queue
                .blocking_dispatch(&mut state)
                .map_err(Error::Dispatch)?;
        }

        Ok(Self {
            queue,
            state,
            shm,
            surface,
            _xdg_surface: xdg_surface,
            _toplevel: toplevel,
            buffers: None,
            scaler: None,
        })
    }

    /// Must run regularly even with no frames to show: buffers are only marked
    /// free, and pings only answered, from here.
    pub fn pump(&mut self) -> Result<(), Error> {
        self.queue.flush().map_err(Error::Io)?;

        if let Some(guard) = self.queue.prepare_read() {
            match guard.read() {
                Ok(_count) => {}
                Err(wayland_client::backend::WaylandError::Io(error))
                    if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(Error::Io(error)),
            }
        }

        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(Error::Dispatch)?;

        if self.state.closed {
            return Err(Error::Closed);
        }

        Ok(())
    }

    /// Committed as soon as it is drawn, without waiting for a frame callback:
    /// the compositor shows whichever buffer is newest when it next repaints,
    /// and releases the one it replaced.
    pub fn show(&mut self, frame: &ffmpeg::frame::Video) -> Result<Shown, Error> {
        let mut scaler = match self.scaler.take() {
            Some(scaler) if scaler.matches(frame) => scaler,
            _ => Scaler::new(frame)?,
        };

        let shown = self.present(frame.width(), frame.height(), |target, geometry| {
            scaler.convert(frame, target, geometry)
        });

        self.scaler = Some(scaler);

        shown
    }

    /// `draw` gets the buffer's XRGB8888 pixels and their stride in bytes.
    pub fn draw(
        &mut self,
        width: u32,
        height: u32,
        draw: impl FnOnce(&mut [u8], usize),
    ) -> Result<Shown, Error> {
        self.present(width, height, |target, geometry| {
            draw(target, geometry.stride());
            Ok(())
        })
    }

    #[must_use]
    pub fn configured_size(&self) -> Option<(u32, u32)> {
        self.state.configured_size
    }

    fn present(
        &mut self,
        width: u32,
        height: u32,
        fill: impl FnOnce(&mut [u8], crate::geometry::Geometry) -> Result<(), Error>,
    ) -> Result<Shown, Error> {
        self.pump()?;

        if !self.state.configured {
            return Ok(Shown::NotConfigured);
        }

        let buffers = match &mut self.buffers {
            Some(buffers)
                if (buffers.geometry.width(), buffers.geometry.height()) == (width, height) =>
            {
                buffers
            }
            slot => {
                if let Some(previous) = slot.take() {
                    previous.destroy();
                }

                self.state.busy = vec![false; BUFFER_COUNT];

                slot.insert(Buffers::new(
                    &self.shm,
                    &self.queue.handle(),
                    crate::geometry::Geometry::packed(width, height)?,
                )?)
            }
        };

        let Some(index) = self.state.busy.iter().position(|busy| !busy) else {
            return Ok(Shown::NoFreeBuffer);
        };

        let started = std::time::Instant::now();
        let geometry = buffers.geometry;

        fill(buffers.slot_mut(index), geometry)?;

        let draw = started.elapsed();
        let started = std::time::Instant::now();

        self.state.busy[index] = true;

        self.surface.attach(Some(&buffers.buffers[index]), 0, 0);
        self.surface
            .damage_buffer(0, 0, geometry.width_i32(), geometry.height_i32());
        self.surface.commit();

        self.queue.flush().map_err(Error::Io)?;

        Ok(Shown::Displayed {
            draw,
            commit: started.elapsed(),
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    RuntimeDir(#[from] crate::xdg::Error),
    #[error(transparent)]
    WaylandDisplay(#[from] crate::sink::wayland_display::Error),
    #[error("Cannot connect to the Wayland compositor")]
    Connect(#[source] wayland_client::ConnectError),
    #[error("Cannot connect to the Wayland socket")]
    Socket(#[source] std::io::Error),
    #[error("Cannot list the compositor's globals")]
    Globals(#[source] wayland_client::globals::GlobalError),
    #[error("Compositor lacks a required interface")]
    Bind(#[source] wayland_client::globals::BindError),
    #[error("Wayland protocol error")]
    Dispatch(#[source] wayland_client::DispatchError),
    #[error("Wayland connection failed")]
    Io(#[source] wayland_client::backend::WaylandError),
    #[error("Output {0} not found on this compositor")]
    OutputNotFound(crate::OutputName),
    #[error("The compositor closed the window")]
    Closed,
    #[error("Cannot allocate shared memory for frames")]
    Memory(#[source] std::io::Error),
    #[error("Failed to convert a frame for display")]
    Convert(#[source] ffmpeg::Error),
    #[error(transparent)]
    Geometry(#[from] crate::geometry::GeometryError),
}

const WAYLAND_DISPLAY: cmd_proc::EnvVariableName =
    cmd_proc::EnvVariableName::from_static_or_panic("WAYLAND_DISPLAY");

/// Over SSH the session's `WAYLAND_DISPLAY` is absent, so the one socket in the
/// runtime directory is used instead.
fn connect() -> Result<wayland_client::Connection, Error> {
    if WAYLAND_DISPLAY.is_present() {
        return wayland_client::Connection::connect_to_env().map_err(Error::Connect);
    }

    let runtime_dir = crate::xdg::runtime_dir()?;
    let display = crate::sink::WaylandDisplay::from_runtime_dir()?;

    let socket = std::os::unix::net::UnixStream::connect(runtime_dir.join(display.name()))
        .map_err(Error::Socket)?;

    wayland_client::Connection::from_socket(socket).map_err(Error::Connect)
}

struct Scaler {
    key: (ffmpeg::format::Pixel, u32, u32),
    context: ffmpeg::software::scaling::Context,
}

impl Scaler {
    fn new(frame: &ffmpeg::frame::Video) -> Result<Self, Error> {
        Ok(Self {
            key: (frame.format(), frame.width(), frame.height()),
            context: ffmpeg::software::scaling::Context::get(
                frame.format(),
                frame.width(),
                frame.height(),
                PIXEL_FORMAT,
                frame.width(),
                frame.height(),
                // The stream decodes to planar RGB, so this only interleaves
                // the planes: no colour maths, no filtering.
                ffmpeg::software::scaling::Flags::BILINEAR,
            )
            .map_err(Error::Convert)?,
        })
    }

    fn matches(&self, frame: &ffmpeg::frame::Video) -> bool {
        self.key == (frame.format(), frame.width(), frame.height())
    }

    /// Written into the shared memory directly, rather than into a frame of its
    /// own and copied over: a 1080p RGB frame is 8 MB, and the copy would read
    /// and write all of it again.
    fn convert(
        &mut self,
        frame: &ffmpeg::frame::Video,
        target: &mut [u8],
        geometry: crate::geometry::Geometry,
    ) -> Result<(), Error> {
        let destination: [*mut u8; 4] = [
            target.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ];
        let destination_strides: [std::ffi::c_int; 4] = [geometry.stride_i32(), 0, 0, 0];

        // SAFETY: the scaler was built for this frame's exact format and size,
        // so it reads only the planes and rows the frame has. The target was
        // allocated for the same size, so it holds `height` rows of `stride`
        // bytes, and each converted row is `width * 4` bytes, no more than
        // `stride`. The target is a buffer the compositor has released, so
        // nothing else reads it while this writes.
        let rows = unsafe {
            let source = &*frame.as_ptr();

            ffmpeg::ffi::sws_scale(
                self.context.as_mut_ptr(),
                source.data.as_ptr().cast::<*const u8>(),
                source.linesize.as_ptr(),
                0,
                geometry.height_i32(),
                destination.as_ptr(),
                destination_strides.as_ptr(),
            )
        };

        if rows < 0 {
            return Err(Error::Convert(ffmpeg::Error::from(rows)));
        }

        Ok(())
    }
}

struct Buffers {
    geometry: crate::geometry::Geometry,
    memory: memmap2::MmapMut,
    buffers: Vec<wl_buffer::WlBuffer>,
    pool: wl_shm_pool::WlShmPool,
}

impl Buffers {
    fn new(
        shm: &wl_shm::WlShm,
        handle: &wayland_client::QueueHandle<State>,
        geometry: crate::geometry::Geometry,
    ) -> Result<Self, Error> {
        // All buffers stacked into one pool, validated as one tall image so
        // every offset into it fits as well.
        let pool_geometry = crate::geometry::Geometry::packed(
            geometry.width(),
            geometry.height().saturating_mul(BUFFER_COUNT as u32),
        )?;

        let crate::shm::Mapping { file, memory } =
            crate::shm::Mapping::new(APP_ID, pool_geometry.size()).map_err(Error::Memory)?;

        let pool = shm.create_pool(
            std::os::fd::AsFd::as_fd(&file),
            pool_geometry.size_i32(),
            handle,
            (),
        );

        let buffers = (0..BUFFER_COUNT)
            .scan(0, |offset, index| {
                let buffer = pool.create_buffer(
                    *offset,
                    geometry.width_i32(),
                    geometry.height_i32(),
                    geometry.stride_i32(),
                    SHM_FORMAT,
                    handle,
                    index,
                );

                *offset += geometry.size_i32();

                Some(buffer)
            })
            .collect();

        Ok(Self {
            geometry,
            memory,
            buffers,
            pool,
        })
    }

    fn slot_mut(&mut self, index: usize) -> &mut [u8] {
        let buffer_size = self.geometry.size();

        &mut self.memory[index * buffer_size..(index + 1) * buffer_size]
    }

    /// Explicit rather than `Drop`, because sending a request may flush the
    /// connection, and that is IO.
    fn destroy(self) {
        for buffer in &self.buffers {
            buffer.destroy();
        }

        self.pool.destroy();
    }
}

struct State {
    /// Indexed like the bound outputs, filled in by their name events.
    output_names: Vec<Option<String>>,
    /// Indexed like the buffers: set on attach, cleared on release.
    busy: Vec<bool>,
    configured: bool,
    configured_size: Option<(u32, u32)>,
    closed: bool,
    shm_formats: Vec<wayland_client::WEnum<wl_shm::Format>>,
}

impl wayland_client::Dispatch<wl_shm::WlShm, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &wl_shm::WlShm,
        event: wl_shm::Event,
        _data: &(),
        _connection: &wayland_client::Connection,
        _handle: &wayland_client::QueueHandle<Self>,
    ) {
        if let wl_shm::Event::Format { format } = event {
            state.shm_formats.push(format);
        }
    }
}

impl wayland_client::Dispatch<wl_registry::WlRegistry, wayland_client::globals::GlobalListContents>
    for State
{
    /// Globals appearing later, such as a monitor plugged in, are not needed:
    /// the target output was chosen at startup.
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &wayland_client::globals::GlobalListContents,
        _connection: &wayland_client::Connection,
        _handle: &wayland_client::QueueHandle<Self>,
    ) {
    }
}

impl wayland_client::Dispatch<wl_output::WlOutput, usize> for State {
    fn event(
        state: &mut Self,
        _proxy: &wl_output::WlOutput,
        event: wl_output::Event,
        index: &usize,
        _connection: &wayland_client::Connection,
        _handle: &wayland_client::QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            state.output_names[*index] = Some(name);
        }
    }
}

impl wayland_client::Dispatch<wl_buffer::WlBuffer, usize> for State {
    fn event(
        state: &mut Self,
        _proxy: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        index: &usize,
        _connection: &wayland_client::Connection,
        _handle: &wayland_client::QueueHandle<Self>,
    ) {
        // A release for a buffer of a previous size finds no slot; ignore it.
        if let wl_buffer::Event::Release = event
            && let Some(busy) = state.busy.get_mut(*index)
        {
            *busy = false;
        }
    }
}

impl wayland_client::Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(
        _state: &mut Self,
        proxy: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _data: &(),
        _connection: &wayland_client::Connection,
        _handle: &wayland_client::QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            proxy.pong(serial);
        }
    }
}

impl wayland_client::Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _data: &(),
        _connection: &wayland_client::Connection,
        _handle: &wayland_client::QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            proxy.ack_configure(serial);
            state.configured = true;
        }
    }
}

impl wayland_client::Dispatch<xdg_toplevel::XdgToplevel, ()> for State {
    /// The configured size is recorded but not imposed: a stream's buffers are
    /// the stream's size, and the compositor centres a fullscreen surface
    /// smaller than the output. A zero dimension means the client may choose.
    fn event(
        state: &mut Self,
        _proxy: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _data: &(),
        _connection: &wayland_client::Connection,
        _handle: &wayland_client::QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => {
                state.configured_size = u32::try_from(width)
                    .ok()
                    .zip(u32::try_from(height).ok())
                    .filter(|(width, height)| *width > 0 && *height > 0);
            }
            xdg_toplevel::Event::Close => state.closed = true,
            _ => {}
        }
    }
}

wayland_client::delegate_noop!(State: ignore wl_compositor::WlCompositor);
wayland_client::delegate_noop!(State: ignore wl_surface::WlSurface);
wayland_client::delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
