const BYTES_PER_PIXEL: i32 = 4;

/// Rows of four-byte pixels, `stride` bytes apart.
///
/// Stored as `i32` because that is what both ends take: `wl_shm` sizes and
/// offsets, and FFmpeg's heights and line sizes, are all `i32`. Unsigned types
/// would only move the conversion to every call site. Construction checks each
/// value, and the total size, to be a non-negative `i32`, with each row's pixels
/// within its stride, so the unsigned views for FFmpeg's frame API and for
/// slicing are lossless.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Geometry {
    width: i32,
    height: i32,
    stride: i32,
}

#[derive(Debug, thiserror::Error)]
#[error("A {width}x{height} image with {stride}-byte rows is not supported")]
pub struct GeometryError {
    width: u32,
    height: u32,
    stride: u32,
}

impl Geometry {
    pub(crate) fn new(width: u32, height: u32, stride: u32) -> Result<Self, GeometryError> {
        let error = GeometryError {
            width,
            height,
            stride,
        };

        let (Ok(width), Ok(height), Ok(stride)) = (
            i32::try_from(width),
            i32::try_from(height),
            i32::try_from(stride),
        ) else {
            return Err(error);
        };

        let row_fits = width
            .checked_mul(BYTES_PER_PIXEL)
            .is_some_and(|row| row <= stride);

        if row_fits && height.checked_mul(stride).is_some() {
            Ok(Self {
                width,
                height,
                stride,
            })
        } else {
            Err(error)
        }
    }

    /// Rows with no padding after their pixels.
    pub(crate) fn packed(width: u32, height: u32) -> Result<Self, GeometryError> {
        Self::new(
            width,
            height,
            width.saturating_mul(BYTES_PER_PIXEL.cast_unsigned()),
        )
    }

    pub(crate) fn width(self) -> u32 {
        self.width.cast_unsigned()
    }

    pub(crate) fn height(self) -> u32 {
        self.height.cast_unsigned()
    }

    pub(crate) fn rows(self) -> usize {
        crate::widen::usize_from_u32(self.height())
    }

    pub(crate) fn row_length(self) -> usize {
        crate::widen::usize_from_u32((self.width * BYTES_PER_PIXEL).cast_unsigned())
    }

    pub(crate) fn stride(self) -> usize {
        crate::widen::usize_from_u32(self.stride.cast_unsigned())
    }

    pub(crate) fn size(self) -> usize {
        crate::widen::usize_from_u32(self.size_i32().cast_unsigned())
    }

    pub(crate) fn width_i32(self) -> i32 {
        self.width
    }

    pub(crate) fn height_i32(self) -> i32 {
        self.height
    }

    pub(crate) fn stride_i32(self) -> i32 {
        self.stride
    }

    pub(crate) fn size_i32(self) -> i32 {
        self.height * self.stride
    }
}

#[cfg(test)]
mod tests {
    use super::Geometry;

    #[test]
    fn test_packed() {
        let geometry = Geometry::packed(1920, 1080).unwrap();

        assert_eq!(geometry.stride(), 7680);
        assert_eq!(geometry.row_length(), 7680);
        assert_eq!(geometry.size(), 8_294_400);
        assert_eq!(geometry.size_i32(), 8_294_400);
    }

    #[test]
    fn test_padded_stride() {
        let geometry = Geometry::new(1366, 768, 5504).unwrap();

        assert_eq!(geometry.row_length(), 5464);
        assert_eq!(geometry.stride(), 5504);
    }

    #[test]
    fn test_reject_row_longer_than_stride() {
        assert!(Geometry::new(1920, 1080, 7676).is_err());
    }

    #[test]
    fn test_reject_dimension_beyond_i32() {
        assert!(Geometry::new(1, u32::MAX, 4).is_err());
        assert!(Geometry::packed(u32::MAX, 1).is_err());
    }

    #[test]
    fn test_reject_size_beyond_i32() {
        assert!(Geometry::packed(32768, 16384).is_err());
        assert!(Geometry::packed(32768, 16383).is_ok());
    }
}
