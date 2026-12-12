use ffmpeg_next as ffmpeg;

/// Test pattern geometry; capture takes the output's own.
const PATTERN_WIDTH: u32 = 1920;
const PATTERN_HEIGHT: u32 = 1080;

/// Upper bound on the frame rate. Capture paces itself to the output's changes
/// and the test pattern to this.
const FRAME_RATE: u16 = 60;

/// Over SSH nothing is lost and the receiver is there from the start, so the
/// opening keyframe is the only one needed; x264 treats this as unbounded. The
/// encoder restarting, on a size change, still opens with a keyframe.
const KEYFRAME_INTERVAL: u32 = 1 << 30;

const REPORT_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

pub enum Picture {
    Capture(crate::OutputName),
    TestPattern,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Failed to initialise FFmpeg")]
    Init(#[source] ffmpeg::Error),
    #[error(transparent)]
    Capture(#[from] crate::source::capture::Error),
    #[error(transparent)]
    Encoder(#[from] crate::source::encoder::Error),
    #[error("Failed to write the stream to the sink")]
    Write(#[source] std::io::Error),
}

pub fn run(stdin: std::io::PipeWriter, picture: &Picture) -> Result<(), Error> {
    ffmpeg::init().map_err(Error::Init)?;

    let mut output = Output::new(stdin);

    let mut frames = match picture {
        Picture::Capture(name) => {
            log::info!("sending {name}");
            Frames::Capture(crate::source::capture::Capture::open(name)?)
        }
        Picture::TestPattern => {
            log::info!("sending {PATTERN_WIDTH}x{PATTERN_HEIGHT} test pattern");
            Frames::TestPattern(crate::source::test_pattern::TestPattern::new(
                PATTERN_WIDTH,
                PATTERN_HEIGHT,
            ))
        }
    };

    let mut encoder: Option<SizedEncoder> = None;
    let mut statistics = Statistics::new();

    let interval = std::time::Duration::from_secs(1) / u32::from(FRAME_RATE);
    let mut deadline = std::time::Instant::now();

    // Whether the sink may be missing a change. True at the start, when it has
    // nothing at all.
    let mut behind = true;

    loop {
        // Checked before capturing rather than after, so a backlog costs no
        // capture, and the encoder never references a frame that was not sent.
        if output.ready()? {
            // Capture only waits for changes once the sink is current. After a
            // backlog the change that caused it may have been the last one,
            // and waiting for the next would leave the sink showing a stale
            // picture until then.
            let frame = frames.next(behind, &mut statistics)?;
            let size = (frame.width(), frame.height());
            behind = false;

            let encoder = match &mut encoder {
                Some(encoder) if encoder.size == size => encoder,
                slot => {
                    log::info!("encoding {}x{}", size.0, size.1);

                    slot.insert(SizedEncoder {
                        size,
                        encoder: crate::source::encoder::Encoder::open(
                            size.0,
                            size.1,
                            FRAME_RATE,
                            KEYFRAME_INTERVAL,
                        )?,
                    })
                }
            };

            let started = std::time::Instant::now();
            let mut sending = std::time::Duration::ZERO;

            encoder.encoder.encode(frame, |keyframe, data| {
                let send_started = std::time::Instant::now();

                statistics.bytes += data.len();
                statistics.keyframes += u32::from(keyframe);

                output.send(keyframe, data)?;

                sending += send_started.elapsed();

                Ok::<(), Error>(())
            })?;

            statistics.encode.record(started.elapsed() - sending);
            statistics.frames += 1;
        } else {
            statistics.skipped += 1;
            behind = true;
        }

        statistics.report_if_due();

        deadline += interval;

        match deadline.checked_duration_since(std::time::Instant::now()) {
            Some(wait) => std::thread::sleep(wait),
            // Behind schedule: carry on from now rather than bursting to catch up.
            None => deadline = std::time::Instant::now(),
        }
    }
}

/// Where encoded frames go: the SSH session's stdin, written on a thread of
/// its own, so a write blocking on a full pipe holds up neither capture nor
/// encoding.
struct Output {
    frames: std::sync::mpsc::SyncSender<(bool, Vec<u8>)>,
    busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    writer: Option<std::thread::JoinHandle<std::io::Result<()>>>,
}

impl Output {
    fn new(stdin: std::io::PipeWriter) -> Self {
        let (frames, pending) = std::sync::mpsc::sync_channel::<(bool, Vec<u8>)>(1);
        let busy = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

        let writer = {
            let busy = std::sync::Arc::clone(&busy);

            std::thread::spawn(move || {
                let mut writer = crate::transport::Writer::new(stdin)?;

                for (keyframe, data) in pending {
                    writer.write(keyframe, &data)?;
                    busy.store(false, std::sync::atomic::Ordering::Release);
                }

                Ok(())
            })
        };

        Self {
            frames,
            busy,
            writer: Some(writer),
        }
    }

    /// False while the writer is still on the previous frame: the pipe into SSH
    /// is full, and what is already buffered is all the delay allowed.
    fn ready(&mut self) -> Result<bool, Error> {
        // A writer that stopped did so on an error; surface it.
        if let Some(writer) = self.writer.take_if(|writer| writer.is_finished()) {
            writer.join().unwrap().map_err(Error::Write)?;
            return Err(Error::Write(std::io::ErrorKind::BrokenPipe.into()));
        }

        Ok(!self.busy.load(std::sync::atomic::Ordering::Acquire))
    }

    /// Copied once, to outlive the encoder's buffer on the writer thread;
    /// compressed, so kilobytes.
    fn send(&mut self, keyframe: bool, data: &[u8]) -> Result<(), Error> {
        self.busy.store(true, std::sync::atomic::Ordering::Release);

        self.frames
            .send((keyframe, data.to_vec()))
            .map_err(|_error| Error::Write(std::io::ErrorKind::BrokenPipe.into()))
    }
}

struct SizedEncoder {
    size: (u32, u32),
    encoder: crate::source::encoder::Encoder,
}

#[allow(
    clippy::large_enum_variant,
    reason = "exactly one lives for the whole stream; the size difference costs nothing"
)]
enum Frames {
    Capture(crate::source::capture::Capture),
    TestPattern(crate::source::test_pattern::TestPattern),
}

impl Frames {
    /// The test pattern changes every frame, so it never waits.
    fn next(
        &mut self,
        current: bool,
        statistics: &mut Statistics,
    ) -> Result<&ffmpeg::frame::Video, Error> {
        match self {
            Self::Capture(capture) => {
                let (frame, copy) = capture.next(current)?;
                statistics.captured += 1;
                statistics.copy.record(copy);
                Ok(frame)
            }
            Self::TestPattern(pattern) => Ok(pattern.next_frame()),
        }
    }
}

struct Statistics {
    interval_started: std::time::Instant,
    captured: u32,
    frames: u32,
    skipped: u32,
    bytes: usize,
    keyframes: u32,
    copy: crate::timing::Timing,
    encode: crate::timing::Timing,
}

impl Statistics {
    fn new() -> Self {
        Self {
            interval_started: std::time::Instant::now(),
            captured: 0,
            frames: 0,
            skipped: 0,
            bytes: 0,
            keyframes: 0,
            copy: crate::timing::Timing::default(),
            encode: crate::timing::Timing::default(),
        }
    }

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

        log::info!(
            "send: {:.1} fps {kbit_per_second:.0} kbit/s keyframes {} skipped {} copy {} encode {} ms",
            f64::from(self.frames) / seconds,
            self.keyframes,
            self.skipped,
            self.copy.format(self.captured),
            self.encode.format(self.frames),
        );

        *self = Self::new();
    }
}
