use ffmpeg_next as ffmpeg;

/// Pixels in the encoder's byte order: blue, green, red, ignored.
const BACKGROUND: [u8; 4] = [64, 64, 64, 0];
const BAR: [u8; 4] = [235, 235, 235, 0];
const BYTES_PER_PIXEL: usize = 4;
const BAR_WIDTH: usize = 64;

/// Pixels the bar moves per frame, so dropped or repeated frames are visible.
const BAR_STEP: usize = 8;

/// Stands in for capture, to tell its problems apart from everything after it.
/// It changes every frame, so it exercises the stream at its full frame rate.
pub struct TestPattern {
    frame: ffmpeg::frame::Video,
    bar_start: usize,
    pts: i64,
}

impl TestPattern {
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            frame: ffmpeg::frame::Video::new(crate::source::encoder::PIXEL_FORMAT, width, height),
            bar_start: 0,
            pts: 0,
        }
    }

    pub fn next_frame(&mut self) -> &ffmpeg::frame::Video {
        let width = crate::widen::usize_from_u32(self.frame.width());
        let height = crate::widen::usize_from_u32(self.frame.height());
        let stride = self.frame.stride(0);
        let bar = self.bar_start..(self.bar_start + BAR_WIDTH).min(width);

        for row in self.frame.data_mut(0).chunks_mut(stride).take(height) {
            for (column, pixel) in row[..width * BYTES_PER_PIXEL]
                .as_chunks_mut::<BYTES_PER_PIXEL>()
                .0
                .iter_mut()
                .enumerate()
            {
                *pixel = if bar.contains(&column) {
                    BAR
                } else {
                    BACKGROUND
                };
            }
        }

        self.frame.set_pts(Some(self.pts));
        self.pts += 1;
        self.bar_start = (self.bar_start + BAR_STEP) % width;

        &self.frame
    }
}
