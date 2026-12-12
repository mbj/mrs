use ffmpeg_next as ffmpeg;
use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1 as screencopy_frame, zwlr_screencopy_manager_v1 as screencopy_manager,
};

/// `wl_output.name` arrived in version 4; without it outputs cannot be matched
/// to the names Sway uses.
const OUTPUT_VERSION: u32 = 4;

/// Version 3 announces every buffer type before the client has to pick one,
/// ending with `buffer_done`.
const SCREENCOPY_VERSION: u32 = 3;

/// Draw the cursor into captured frames: the sink shows no cursor of its own.
const OVERLAY_CURSOR: i32 = 1;

const MEMFD_NAME: &str = "swaybridge-capture";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Cannot connect to the Wayland compositor")]
    Connect(#[source] wayland_client::ConnectError),
    #[error("Cannot list the compositor's globals")]
    Globals(#[source] wayland_client::globals::GlobalError),
    #[error("Compositor lacks a required interface")]
    Bind(#[source] wayland_client::globals::BindError),
    #[error("Wayland protocol error")]
    Dispatch(#[source] wayland_client::DispatchError),
    #[error("Output {0} not found on this compositor")]
    OutputNotFound(crate::OutputName),
    #[error("The compositor failed to capture a frame")]
    Failed,
    #[error("The compositor offers no shared-memory buffer to capture into")]
    NoShmBuffer,
    #[error("Captured pixel format {0:?} is not supported")]
    FormatUnsupported(wayland_client::WEnum<wl_shm::Format>),
    #[error("Cannot allocate shared memory for captures")]
    Memory(#[source] std::io::Error),
    #[error("Failed to convert a captured frame for encoding")]
    Convert(#[source] ffmpeg::Error),
    #[error(transparent)]
    Geometry(#[from] crate::geometry::GeometryError),
}

pub struct Capture {
    queue: wayland_client::EventQueue<State>,
    state: State,
    manager: screencopy_manager::ZwlrScreencopyManagerV1,
    shm: wl_shm::WlShm,
    output: wl_output::WlOutput,
    buffer: Option<CaptureBuffer>,
    scaler: Option<Scaler>,
    frame: ffmpeg::frame::Video,
    index: i64,
}

impl Capture {
    pub fn open(output: &crate::OutputName) -> Result<Self, Error> {
        let connection = wayland_client::Connection::connect_to_env().map_err(Error::Connect)?;

        let (globals, mut queue) =
            wayland_client::globals::registry_queue_init::<State>(&connection)
                .map_err(Error::Globals)?;

        let handle = queue.handle();

        let manager: screencopy_manager::ZwlrScreencopyManagerV1 = globals
            .bind(&handle, SCREENCOPY_VERSION..=SCREENCOPY_VERSION, ())
            .map_err(Error::Bind)?;

        let shm: wl_shm::WlShm = globals.bind(&handle, 1..=1, ()).map_err(Error::Bind)?;

        let mut outputs: Vec<wl_output::WlOutput> = globals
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
            offer: None,
            buffer_done: false,
            y_invert: false,
            outcome: None,
        };

        // Each output sends its name in response to the bind.
        queue.roundtrip(&mut state).map_err(Error::Dispatch)?;

        let target = state
            .output_names
            .iter()
            .position(|name| name.as_deref() == Some(output.as_str()))
            .ok_or_else(|| Error::OutputNotFound(output.clone()))?;

        Ok(Self {
            queue,
            state,
            manager,
            shm,
            output: outputs.swap_remove(target),
            buffer: None,
            scaler: None,
            frame: ffmpeg::frame::Video::empty(),
            index: 0,
        })
    }

    /// Waits until something on the output changed since the previous capture,
    /// however long that is, then for its next repaint. With `current`, takes
    /// the output as it is at its next repaint instead: for the first frame,
    /// and for catching up on changes whose frames were never sent.
    pub fn next(
        &mut self,
        current: bool,
    ) -> Result<(&ffmpeg::frame::Video, std::time::Duration), Error> {
        let handle = self.queue.handle();

        self.state.offer = None;
        self.state.buffer_done = false;
        self.state.y_invert = false;
        self.state.outcome = None;

        let frame = self
            .manager
            .capture_output(OVERLAY_CURSOR, &self.output, &handle, ());

        self.dispatch_until(|state| state.buffer_done)?;

        let offer = self.state.offer.ok_or(Error::NoShmBuffer)?;
        let geometry = crate::geometry::Geometry::new(offer.width, offer.height, offer.stride)?;

        // Held locally while the compositor copies into it, so dispatching can
        // borrow `self`; put back once the frame is converted.
        let buffer = match self.buffer.take() {
            Some(buffer) if buffer.offer == offer => buffer,
            previous => {
                if let Some(previous) = previous {
                    previous.destroy();
                }

                CaptureBuffer::new(&self.shm, &handle, offer, geometry)?
            }
        };

        if current {
            frame.copy(&buffer.buffer);
        } else {
            frame.copy_with_damage(&buffer.buffer);
        }

        self.dispatch_until(|state| state.outcome.is_some())?;

        frame.destroy();

        if self.state.outcome == Some(Outcome::Failed) {
            return Err(Error::Failed);
        }

        let started = std::time::Instant::now();
        let converted = self.convert(&buffer.mapping.memory, offer.format, geometry);

        self.buffer = Some(buffer);
        converted?;

        Ok((&self.frame, started.elapsed()))
    }

    fn dispatch_until(&mut self, done: impl Fn(&State) -> bool) -> Result<(), Error> {
        while !done(&self.state) {
            self.queue
                .blocking_dispatch(&mut self.state)
                .map_err(Error::Dispatch)?;
        }

        Ok(())
    }

    /// The compositor's usual byte order is the encoder's own, so that is a
    /// copy of each row. Other orders go through swscale, which then only
    /// reorders channels.
    fn convert(
        &mut self,
        memory: &[u8],
        format: wayland_client::WEnum<wl_shm::Format>,
        geometry: crate::geometry::Geometry,
    ) -> Result<(), Error> {
        let source_format = pixel_format(format)?;

        if self.frame.width() != geometry.width()
            || self.frame.height() != geometry.height()
            || self.frame.format() != crate::source::encoder::PIXEL_FORMAT
        {
            self.frame = ffmpeg::frame::Video::new(
                crate::source::encoder::PIXEL_FORMAT,
                geometry.width(),
                geometry.height(),
            );
        }

        if source_format == crate::source::encoder::PIXEL_FORMAT {
            self.copy_rows(memory, geometry);
        } else {
            self.reorder(memory, geometry, source_format)?;
        }

        self.frame.set_pts(Some(self.index));
        self.index += 1;

        Ok(())
    }

    /// Copy row by row: the two strides may differ, and an inverted capture
    /// is stored bottom row first.
    fn copy_rows(&mut self, memory: &[u8], geometry: crate::geometry::Geometry) {
        let source_stride = geometry.stride();
        let height = geometry.rows();
        let row_length = geometry.row_length();
        let target_stride = self.frame.stride(0);
        let target = self.frame.data_mut(0);

        for (row, source) in memory.chunks(source_stride).take(height).enumerate() {
            let target_row = if self.state.y_invert {
                height - 1 - row
            } else {
                row
            };

            target[target_row * target_stride..][..row_length]
                .copy_from_slice(&source[..row_length]);
        }
    }

    fn reorder(
        &mut self,
        memory: &[u8],
        geometry: crate::geometry::Geometry,
        source_format: ffmpeg::format::Pixel,
    ) -> Result<(), Error> {
        let key = (source_format, geometry.width(), geometry.height());

        let scaler = match &mut self.scaler {
            Some(scaler) if scaler.key == key => scaler,
            slot => slot.insert(Scaler {
                key,
                // Same size and both RGB, so the filter is never applied.
                context: ffmpeg::software::scaling::Context::get(
                    source_format,
                    geometry.width(),
                    geometry.height(),
                    crate::source::encoder::PIXEL_FORMAT,
                    geometry.width(),
                    geometry.height(),
                    ffmpeg::software::scaling::Flags::BILINEAR,
                )
                .map_err(Error::Convert)?,
            }),
        };

        let (first_row, source_stride) = if self.state.y_invert {
            (
                memory[(geometry.rows() - 1) * geometry.stride()..].as_ptr(),
                -geometry.stride_i32(),
            )
        } else {
            (memory.as_ptr(), geometry.stride_i32())
        };

        let source: [*const u8; 4] = [
            first_row,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
        ];
        let source_strides: [std::ffi::c_int; 4] = [source_stride, 0, 0, 0];

        // SAFETY: the scaler was built for this capture's exact format and
        // size, and the mapping holds `height` rows of `stride` bytes as the
        // compositor announced, so every row read lies inside it, whichever
        // direction they are walked. The target frame was allocated for the
        // same size in the scaler's output format. The compositor has reported
        // the copy done, so it no longer writes the mapping.
        let rows = unsafe {
            let target = &mut *self.frame.as_mut_ptr();

            ffmpeg::ffi::sws_scale(
                scaler.context.as_mut_ptr(),
                source.as_ptr(),
                source_strides.as_ptr(),
                0,
                geometry.height_i32(),
                target.data.as_ptr().cast::<*mut u8>(),
                target.linesize.as_ptr(),
            )
        };

        if rows < 0 {
            return Err(Error::Convert(ffmpeg::Error::from(rows)));
        }

        Ok(())
    }
}

/// `wl_shm` formats name their channels from the most significant bit of a
/// little-endian word, libav's from the first byte, so the orders are reversed.
/// Alpha is read as padding: an output has nothing behind it to blend with.
fn pixel_format(
    format: wayland_client::WEnum<wl_shm::Format>,
) -> Result<ffmpeg::format::Pixel, Error> {
    match format {
        wayland_client::WEnum::Value(wl_shm::Format::Xrgb8888) => Ok(ffmpeg::format::Pixel::BGRZ),
        wayland_client::WEnum::Value(wl_shm::Format::Argb8888) => Ok(ffmpeg::format::Pixel::BGRZ),
        wayland_client::WEnum::Value(wl_shm::Format::Xbgr8888) => Ok(ffmpeg::format::Pixel::RGBZ),
        wayland_client::WEnum::Value(wl_shm::Format::Abgr8888) => Ok(ffmpeg::format::Pixel::RGBZ),
        other => Err(Error::FormatUnsupported(other)),
    }
}

struct Scaler {
    key: (ffmpeg::format::Pixel, u32, u32),
    context: ffmpeg::software::scaling::Context,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Offer {
    format: wayland_client::WEnum<wl_shm::Format>,
    width: u32,
    height: u32,
    stride: u32,
}

struct CaptureBuffer {
    offer: Offer,
    mapping: crate::shm::Mapping,
    pool: wl_shm_pool::WlShmPool,
    buffer: wl_buffer::WlBuffer,
}

impl CaptureBuffer {
    fn new(
        shm: &wl_shm::WlShm,
        handle: &wayland_client::QueueHandle<State>,
        offer: Offer,
        geometry: crate::geometry::Geometry,
    ) -> Result<Self, Error> {
        let format = offer
            .format
            .into_result()
            .map_err(|_error| Error::FormatUnsupported(offer.format))?;

        let mapping =
            crate::shm::Mapping::new(MEMFD_NAME, geometry.size()).map_err(Error::Memory)?;

        let pool = shm.create_pool(
            std::os::fd::AsFd::as_fd(&mapping.file),
            geometry.size_i32(),
            handle,
            (),
        );

        let buffer = pool.create_buffer(
            0,
            geometry.width_i32(),
            geometry.height_i32(),
            geometry.stride_i32(),
            format,
            handle,
            (),
        );

        Ok(Self {
            offer,
            mapping,
            pool,
            buffer,
        })
    }

    /// Explicit rather than `Drop`, because sending a request may flush the
    /// connection, and that is IO.
    fn destroy(self) {
        self.buffer.destroy();
        self.pool.destroy();
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Outcome {
    Ready,
    Failed,
}

struct State {
    /// Indexed like the bound outputs, filled in by their name events.
    output_names: Vec<Option<String>>,
    offer: Option<Offer>,
    buffer_done: bool,
    y_invert: bool,
    outcome: Option<Outcome>,
}

impl wayland_client::Dispatch<screencopy_frame::ZwlrScreencopyFrameV1, ()> for State {
    fn event(
        state: &mut Self,
        _proxy: &screencopy_frame::ZwlrScreencopyFrameV1,
        event: screencopy_frame::Event,
        _data: &(),
        _connection: &wayland_client::Connection,
        _handle: &wayland_client::QueueHandle<Self>,
    ) {
        match event {
            screencopy_frame::Event::Buffer {
                format,
                width,
                height,
                stride,
            } => {
                state.offer = Some(Offer {
                    format,
                    width,
                    height,
                    stride,
                });
            }
            screencopy_frame::Event::Flags { flags } => {
                state.y_invert = flags
                    .into_result()
                    .is_ok_and(|flags| flags.contains(screencopy_frame::Flags::YInvert));
            }
            screencopy_frame::Event::BufferDone => state.buffer_done = true,
            screencopy_frame::Event::Ready { .. } => state.outcome = Some(Outcome::Ready),
            screencopy_frame::Event::Failed => state.outcome = Some(Outcome::Failed),
            // Which regions changed does not matter: the whole frame is
            // converted and encoded, and the encoder finds what changed.
            // GPU buffers are for when capture moves off the CPU.
            _ => {}
        }
    }
}

impl wayland_client::Dispatch<wl_registry::WlRegistry, wayland_client::globals::GlobalListContents>
    for State
{
    /// Globals appearing later are not needed: the output was chosen at startup.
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

wayland_client::delegate_noop!(State: ignore screencopy_manager::ZwlrScreencopyManagerV1);
wayland_client::delegate_noop!(State: ignore wl_shm::WlShm);
wayland_client::delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
// The capture buffer is only touched after the copy reports done.
wayland_client::delegate_noop!(State: ignore wl_buffer::WlBuffer);
