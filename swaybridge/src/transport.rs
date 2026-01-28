//! The stream runs through the SSH session the source opens to start the
//! receiver: its stdin on the sink. SSH is reliable and ordered, so nothing is
//! lost and nothing needs recovering, and a receiver is always there from the
//! first byte.

const MAGIC: [u8; 2] = *b"SB";
const VERSION: u8 = 1;
const FLAG_KEYFRAME: u8 = 0b0000_0001;

/// Largest frame accepted, as a guard against reading garbage as a length.
///
/// A 4:4:4 1080p keyframe at high quality is in the hundreds of kilobytes; an
/// uncompressed one would be 6 MB.
const MAX_FRAME_LENGTH: u32 = 32 * 1024 * 1024;

#[derive(Debug, Eq, PartialEq)]
pub struct Frame {
    pub keyframe: bool,
    pub data: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("Failed to read the stream")]
    Io(#[source] std::io::Error),
    #[error("Stream does not start with a swaybridge header")]
    BadMagic,
    #[error("Stream version {0:#04x} is not supported")]
    UnsupportedVersion(u8),
    #[error("Frame of {0} bytes exceeds the limit")]
    FrameTooLong(u32),
    #[error("Stream ended inside a frame")]
    Truncated,
}

pub struct Writer<W> {
    inner: W,
}

impl<W: std::io::Write> Writer<W> {
    pub fn new(mut inner: W) -> std::io::Result<Self> {
        inner.write_all(&MAGIC)?;
        inner.write_all(&[VERSION])?;
        inner.flush()?;

        Ok(Self { inner })
    }

    pub fn write(&mut self, keyframe: bool, data: &[u8]) -> std::io::Result<()> {
        let length = u32::try_from(data.len())
            .ok()
            .filter(|length| *length <= MAX_FRAME_LENGTH)
            .ok_or_else(|| std::io::Error::other(format!("frame of {} bytes", data.len())))?;

        let mut header = [0_u8; 5];
        header[0] = if keyframe { FLAG_KEYFRAME } else { 0 };
        header[1..].copy_from_slice(&length.to_be_bytes());

        self.inner.write_all(&header)?;
        self.inner.write_all(data)?;
        self.inner.flush()
    }
}

pub struct Reader<R> {
    inner: R,
}

impl<R: std::io::Read> Reader<R> {
    pub fn new(mut inner: R) -> Result<Self, ReadError> {
        let mut header = [0_u8; 3];

        read_exact(&mut inner, &mut header)?.ok_or(ReadError::Truncated)?;

        if header[..2] != MAGIC {
            return Err(ReadError::BadMagic);
        }

        if header[2] != VERSION {
            return Err(ReadError::UnsupportedVersion(header[2]));
        }

        Ok(Self { inner })
    }

    pub fn read(&mut self) -> Result<Option<Frame>, ReadError> {
        let mut header = [0_u8; 5];

        if read_exact(&mut self.inner, &mut header)?.is_none() {
            return Ok(None);
        }

        let [flags, length @ ..] = header;
        let length = u32::from_be_bytes(length);

        if length > MAX_FRAME_LENGTH {
            return Err(ReadError::FrameTooLong(length));
        }

        let mut data = vec![0; crate::widen::usize_from_u32(length)];

        read_exact(&mut self.inner, &mut data)?.ok_or(ReadError::Truncated)?;

        Ok(Some(Frame {
            keyframe: flags & FLAG_KEYFRAME != 0,
            data,
        }))
    }
}

fn read_exact(inner: &mut impl std::io::Read, buffer: &mut [u8]) -> Result<Option<()>, ReadError> {
    let mut filled = 0;

    while filled < buffer.len() {
        match inner.read(&mut buffer[filled..]) {
            Ok(0) if filled == 0 => return Ok(None),
            Ok(0) => return Err(ReadError::Truncated),
            Ok(count) => filled += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(ReadError::Io(error)),
        }
    }

    Ok(Some(()))
}

#[cfg(test)]
mod tests {
    use super::{Frame, ReadError, Reader, Writer};

    fn encode(frames: &[Frame]) -> Vec<u8> {
        let mut writer = Writer::new(Vec::new()).unwrap();

        for frame in frames {
            writer.write(frame.keyframe, &frame.data).unwrap();
        }

        writer.inner
    }

    fn decode(bytes: &[u8]) -> Result<Vec<Frame>, ReadError> {
        let mut reader = Reader::new(bytes)?;
        let mut frames = Vec::new();

        while let Some(frame) = reader.read()? {
            frames.push(frame);
        }

        Ok(frames)
    }

    #[test]
    fn test_round_trip() {
        let frames = [
            Frame {
                keyframe: true,
                data: vec![1, 2, 3],
            },
            Frame {
                keyframe: false,
                data: Vec::new(),
            },
            Frame {
                keyframe: false,
                data: (0..5000).map(|index| (index % 251) as u8).collect(),
            },
        ];

        assert_eq!(decode(&encode(&frames)).unwrap(), frames);
    }

    #[test]
    fn test_header_only_is_an_empty_stream() {
        assert_eq!(decode(&encode(&[])).unwrap(), []);
    }

    #[test]
    fn test_truncated_frame_is_an_error() {
        let mut bytes = encode(&[Frame {
            keyframe: true,
            data: vec![1, 2, 3],
        }]);
        bytes.pop();

        assert!(matches!(decode(&bytes), Err(ReadError::Truncated)));
    }

    #[test]
    fn test_foreign_stream_is_rejected() {
        assert!(matches!(
            decode(b"GET / HTTP/1.1"),
            Err(ReadError::BadMagic)
        ));
    }

    #[test]
    fn test_other_version_is_rejected() {
        assert!(matches!(
            decode(&[b'S', b'B', 2]),
            Err(ReadError::UnsupportedVersion(2))
        ));
    }

    #[test]
    fn test_oversized_length_is_rejected() {
        let mut bytes = encode(&[]);
        bytes.extend_from_slice(&[0, 0xff, 0xff, 0xff, 0xff]);

        assert!(matches!(decode(&bytes), Err(ReadError::FrameTooLong(_))));
    }
}
