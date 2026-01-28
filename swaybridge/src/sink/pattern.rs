/// XRGB8888 is little-endian, so a pixel's bytes are B, G, R, X.
const BACKGROUND: [u8; 4] = [0x37, 0x37, 0x37, 0xff];
const BAR: [u8; 4] = [0xeb, 0xeb, 0xeb, 0xff];
const BAR_WIDTH: usize = 64;

/// Pixels the bar moves per frame, so dropped or repeated frames are visible.
const BAR_STEP: usize = 8;

const FALLBACK_SIZE: (u32, u32) = (1920, 1080);

pub fn run(output: &crate::OutputName, frame_rate: u32) -> Result<(), crate::sink::display::Error> {
    let mut display =
        crate::sink::display::Display::open(output, &crate::sink::receiver::window_title(output))?;

    let (width, height) = display.configured_size().unwrap_or(FALLBACK_SIZE);
    let pixel_width = crate::widen::usize_from_u32(width);

    log::info!("drawing {width}x{height}@{frame_rate} pattern on {output}");

    let background: Vec<u8> = BACKGROUND.repeat(pixel_width);

    let interval = std::time::Duration::from_secs(1) / frame_rate;
    let mut deadline = std::time::Instant::now();
    let mut statistics = crate::sink::receiver::DisplayStatistics::new();
    let mut bar_start: usize = 0;

    loop {
        let bar = bar_start * 4..(bar_start + BAR_WIDTH).min(pixel_width) * 4;

        let shown = display.draw(width, height, |pixels, stride| {
            for row in pixels.chunks_exact_mut(stride) {
                row[..background.len()].copy_from_slice(&background);

                for pixel in row[bar.clone()].as_chunks_mut::<4>().0 {
                    *pixel = BAR;
                }
            }
        })?;

        statistics.record(&shown);
        statistics.report_if_due();

        bar_start = (bar_start + BAR_STEP) % pixel_width;
        deadline += interval;

        match deadline.checked_duration_since(std::time::Instant::now()) {
            Some(wait) => std::thread::sleep(wait),
            // Behind schedule: carry on from now rather than bursting to catch up.
            None => deadline = std::time::Instant::now(),
        }
    }
}
