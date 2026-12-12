use ffmpeg_next as ffmpeg;

const REPORT_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

/// Small, because every frame here is latency: decoding keeps up with the
/// stream by a wide margin, and display, the slow part, does not hold it up.
/// Should it fill, reading stops, the backlog reaches the source through SSH,
/// and the source skips frames before encoding them.
const FRAME_QUEUE: usize = 2;

/// How long the display goes without handling compositor events while no
/// frames arrive.
const DISPLAY_PUMP_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);

/// Three stages, each on its own thread, because each has a different answer to
/// falling behind:
///
/// - Receiving blocks, pushing back on the source, which skips frames before
///   encoding them.
/// - Decoding must never skip, because every frame depends on the one before
///   it, back to the stream's only keyframe.
/// - Display may skip freely. It shows the newest decoded frame, and one
///   overtaken before it was shown is simply dropped, which costs smoothness
///   in proportion to how slow display is, and nothing else.
///
/// Display runs on the calling thread, which owns the Wayland connection.
///
/// Returns once the stream ends, which is how the source stops it.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Failed to initialise FFmpeg")]
    Init(#[source] ffmpeg::Error),
    #[error("This FFmpeg has no H.264 decoder")]
    DecoderMissing,
    #[error("Failed to open the decoder")]
    OpenDecoder(#[source] ffmpeg::Error),
    #[error("Failed to decode a frame")]
    Decode(#[source] ffmpeg::Error),
    #[error("Failed to read the stream from the source")]
    Read(#[from] crate::transport::ReadError),
    #[error(transparent)]
    Display(#[from] crate::sink::display::Error),
}

pub fn run(output: &crate::OutputName) -> Result<(), Error> {
    ffmpeg::init().map_err(Error::Init)?;

    let decoder = open_decoder()?;

    // Opened before reading, so a sink that cannot display fails before
    // anything is received.
    let mut display = crate::sink::display::Display::open(output, &window_title(output))?;

    let (sender, frames) = std::sync::mpsc::sync_channel(FRAME_QUEUE);
    let latest = std::sync::Arc::new(Latest::new());

    log::info!("receiving on stdin");

    let receiver = std::thread::spawn(move || receive(std::io::stdin().lock(), &sender));

    let decoding = {
        let latest = std::sync::Arc::clone(&latest);

        std::thread::spawn(move || {
            let result = decode(decoder, &frames, &latest);

            latest.close();

            result
        })
    };

    let mut statistics = DisplayStatistics::new();

    loop {
        // Woken periodically without frames, so the compositor's pings and
        // buffer releases are handled while the stream is idle.
        match latest.take(DISPLAY_PUMP_INTERVAL) {
            Taken::Frame { frame, superseded } => {
                statistics.superseded += superseded;
                statistics.record(&display.show(&frame)?);
                statistics.report_if_due();
            }
            Taken::Timeout => display.pump()?,
            Taken::Closed => break,
        }
    }

    decoding.join().unwrap()?;

    // Decoding only ends cleanly when its input does: on error, or at the end
    // of the stream.
    receiver.join().unwrap()
}

/// A slot rather than a queue: display only ever wants the newest frame, and a
/// queue would make it show stale ones first.
struct Latest {
    slot: std::sync::Mutex<Slot>,
    changed: std::sync::Condvar,
}

struct Slot {
    frame: Option<ffmpeg::frame::Video>,
    superseded: u64,
    closed: bool,
}

enum Taken {
    Frame {
        frame: ffmpeg::frame::Video,
        superseded: u64,
    },
    Timeout,
    Closed,
}

impl Latest {
    fn new() -> Self {
        Self {
            slot: std::sync::Mutex::new(Slot {
                frame: None,
                superseded: 0,
                closed: false,
            }),
            changed: std::sync::Condvar::new(),
        }
    }

    fn put(&self, frame: ffmpeg::frame::Video) {
        let mut slot = self.slot.lock().unwrap();

        if slot.frame.replace(frame).is_some() {
            slot.superseded += 1;
        }

        self.changed.notify_one();
    }

    fn close(&self) {
        self.slot.lock().unwrap().closed = true;
        self.changed.notify_one();
    }

    fn take(&self, timeout: std::time::Duration) -> Taken {
        let slot = self.slot.lock().unwrap();

        let (mut slot, _timeout) = self
            .changed
            .wait_timeout_while(slot, timeout, |slot| slot.frame.is_none() && !slot.closed)
            .unwrap();

        match slot.frame.take() {
            Some(frame) => Taken::Frame {
                frame,
                superseded: std::mem::take(&mut slot.superseded),
            },
            None if slot.closed => Taken::Closed,
            None => Taken::Timeout,
        }
    }
}

fn decode(
    mut decoder: ffmpeg::decoder::Video,
    frames: &std::sync::mpsc::Receiver<crate::transport::Frame>,
    latest: &Latest,
) -> Result<(), Error> {
    let mut statistics = DecodeStatistics::new();

    for encoded in frames {
        statistics.frames_in += 1;
        statistics.bytes += encoded.data.len();

        let started = std::time::Instant::now();

        match decoder.send_packet(&ffmpeg::Packet::copy(&encoded.data)) {
            Ok(()) => {}
            // Counted rather than fatal: the decoder conceals the damage. Over
            // a reliable stream this should not happen at all, so a non-zero
            // count points at the encoder or the framing.
            Err(ffmpeg::Error::InvalidData) => statistics.undecodable += 1,
            Err(error) => return Err(Error::Decode(error)),
        }

        loop {
            // A fresh frame each time: the decoded picture is handed over, and
            // its buffers are reference counted, so this copies no pixels.
            let mut frame = ffmpeg::frame::Video::empty();

            match decoder.receive_frame(&mut frame) {
                Ok(()) => {
                    statistics.record_frame(&frame, started.elapsed());
                    latest.put(frame);
                }
                Err(ffmpeg::Error::Other {
                    errno: ffmpeg::error::EAGAIN,
                }) => break,
                Err(ffmpeg::Error::InvalidData) => {
                    statistics.undecodable += 1;
                    break;
                }
                Err(error) => return Err(Error::Decode(error)),
            }
        }

        statistics.report_if_due();
    }

    Ok(())
}

/// Nothing is lost on a stream, so nothing is dropped here either: when the
/// decoder falls behind this blocks, and the backlog reaches the sender, which
/// skips frames before encoding them.
fn receive(
    input: impl std::io::Read,
    frames: &std::sync::mpsc::SyncSender<crate::transport::Frame>,
) -> Result<(), Error> {
    let mut reader = crate::transport::Reader::new(input)?;
    let mut delivered: u64 = 0;
    let mut reported = std::time::Instant::now();

    loop {
        let frame = match reader.read() {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            // The usual way a stream ends: the source is interrupted while
            // writing, and SSH closes the pipe wherever it was.
            Err(crate::transport::ReadError::Truncated) => {
                log::info!("stream ended mid-frame");
                break;
            }
            Err(error) => return Err(error.into()),
        };

        delivered += 1;

        // The decoder failed and is returning its own error.
        if frames.send(frame).is_err() {
            return Ok(());
        }

        if reported.elapsed() >= REPORT_INTERVAL {
            log::info!("transport: delivered {delivered}");
            reported = std::time::Instant::now();
        }
    }

    log::info!("stream ended");

    Ok(())
}

#[must_use]
pub fn window_title(output: &crate::OutputName) -> String {
    format!("swaybridge:{output}")
}

/// No stream parameters are needed up front: the encoder sends them in-band
/// ahead of its keyframe, which opens the stream.
///
/// One thread, because threading is the last thing in the decode path that can
/// add latency and a single thread adds none. Frame threading delays output by
/// the thread count less one; slice threading would need the encoder to emit
/// matching slices. One core sustains a 1080p 4:4:4 stream with a wide margin.
fn open_decoder() -> Result<ffmpeg::decoder::Video, Error> {
    let codec = ffmpeg::decoder::find(ffmpeg::codec::Id::H264).ok_or(Error::DecoderMissing)?;

    let mut context = ffmpeg::codec::Context::new_with_codec(codec);

    context.set_flags(ffmpeg::codec::Flags::LOW_DELAY);
    context.set_threading(ffmpeg::codec::threading::Config {
        kind: ffmpeg::codec::threading::Type::Frame,
        count: 1,
    });

    context.decoder().video().map_err(Error::OpenDecoder)
}

struct DecodeStatistics {
    interval_started: std::time::Instant,
    frames_in: u64,
    bytes: usize,
    undecodable: u64,
    frames: u32,
    decode: crate::timing::Timing,
    shape: Option<(u32, u32, ffmpeg::format::Pixel)>,
}

impl DecodeStatistics {
    fn new() -> Self {
        Self {
            interval_started: std::time::Instant::now(),
            frames_in: 0,
            bytes: 0,
            undecodable: 0,
            frames: 0,
            decode: crate::timing::Timing::default(),
            shape: None,
        }
    }

    fn record_frame(&mut self, frame: &ffmpeg::frame::Video, elapsed: std::time::Duration) {
        self.shape = Some((frame.width(), frame.height(), frame.format()));
        self.frames += 1;
        self.decode.record(elapsed);
    }

    /// Only checked when a frame arrives, so an idle stream logs nothing —
    /// which, under damage-driven capture, is what idle should look like.
    fn report_if_due(&mut self) {
        let elapsed = self.interval_started.elapsed();

        if elapsed < REPORT_INTERVAL {
            return;
        }

        let seconds = elapsed.as_secs_f64();

        #[allow(
            clippy::cast_precision_loss,
            reason = "byte counts within one interval are far below f64's exact range"
        )]
        let kbit_per_second = self.bytes as f64 * 8.0 / 1000.0 / seconds;

        let shape = match self.shape {
            Some((width, height, format)) => format!("{width}x{height} {format:?}"),
            None => "no frames".to_string(),
        };

        log::info!(
            "decode: {shape} {:.1} fps {kbit_per_second:.0} kbit/s {} ms frames in {} undecodable {}",
            f64::from(self.frames) / seconds,
            self.decode.format(self.frames),
            self.frames_in,
            self.undecodable,
        );

        *self = Self::new();
    }
}

pub(crate) struct DisplayStatistics {
    interval_started: std::time::Instant,
    displayed: u32,
    draw: crate::timing::Timing,
    commit: crate::timing::Timing,
    superseded: u64,
    no_free_buffer: u64,
    not_configured: u64,
}

impl DisplayStatistics {
    pub(crate) fn new() -> Self {
        Self {
            interval_started: std::time::Instant::now(),
            displayed: 0,
            draw: crate::timing::Timing::default(),
            commit: crate::timing::Timing::default(),
            superseded: 0,
            no_free_buffer: 0,
            not_configured: 0,
        }
    }

    pub(crate) fn record(&mut self, shown: &crate::sink::display::Shown) {
        match shown {
            crate::sink::display::Shown::Displayed { draw, commit } => {
                self.displayed += 1;
                self.draw.record(*draw);
                self.commit.record(*commit);
            }
            crate::sink::display::Shown::NoFreeBuffer => self.no_free_buffer += 1,
            crate::sink::display::Shown::NotConfigured => self.not_configured += 1,
        }
    }

    pub(crate) fn report_if_due(&mut self) {
        let elapsed = self.interval_started.elapsed();

        if elapsed < REPORT_INTERVAL {
            return;
        }

        log::info!(
            "display: {:.1} fps draw {} commit {} ms superseded {} no-free-buffer {} unconfigured {}",
            f64::from(self.displayed) / elapsed.as_secs_f64(),
            self.draw.format(self.displayed),
            self.commit.format(self.displayed),
            self.superseded,
            self.no_free_buffer,
            self.not_configured,
        );

        *self = Self::new();
    }
}
