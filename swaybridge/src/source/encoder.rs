use ffmpeg_next as ffmpeg;

/// x264's RGB variant codes the channels directly, in the High 4:4:4
/// Predictive profile, instead of after a conversion to YUV. Measured against
/// converting to YUV 4:4:4 first, it cost a third less CPU and reached 52
/// rather than 45 dB PSNR, for about 30 % more bitrate while the screen
/// changes. Capture sends nothing while it does not.
///
/// `zerolatency` turns off x264's lookahead and frame threading, either of which
/// holds frames inside the encoder before emitting them. `ultrafast` keeps the
/// CPU cost of a full desktop stream to a fraction of a core.
const CODEC: &str = "libx264rgb";
const PRESET: &str = "ultrafast";
const TUNE: &str = "zerolatency";

/// Without a constant quality, an encoder opened through the API inherits
/// libavcodec's default target of 200 kbit/s, and libx264 starves a desktop down to that: text
/// turns to mush. 18 is close to visually lossless for x264, which costs a few
/// tens of Mbit/s while the screen changes, little when it does not, and is
/// nothing on a LAN.
const CRF: &str = "18";

/// What the encoder takes, and so what capture and the test pattern produce:
/// blue, green, red and an ignored byte, which is the byte order of the
/// compositor's usual `Xrgb8888` capture format.
///
/// Full colour resolution, never subsampled. Subsampled chroma keeps a quarter
/// of the colour detail, which video hides and desktop text does not: glyph
/// edges, and subpixel antialiasing in particular, are exactly that detail.
/// Software decoders handle this profile; hardware codecs mostly do not.
pub const PIXEL_FORMAT: ffmpeg::format::Pixel = ffmpeg::format::Pixel::BGRZ;

/// Parameter sets are repeated in-band ahead of every keyframe, which x264 does
/// whenever the global-header flag is left unset. That is what lets a receiver
/// join a stream at any keyframe with nothing negotiated up front.
pub struct Encoder {
    encoder: ffmpeg::encoder::Video,
    packet: ffmpeg::Packet,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Encoder {0} not found in this FFmpeg")]
    NotFound(&'static str),
    #[error("Failed to open the encoder")]
    Open(#[source] ffmpeg::Error),
    #[error("Failed to encode a frame")]
    Encode(#[source] ffmpeg::Error),
    #[error("Encoder produced a packet with no data")]
    PacketEmpty,
}

impl Encoder {
    pub fn open(
        width: u32,
        height: u32,
        frame_rate: u16,
        keyframe_interval: u32,
    ) -> Result<Self, Error> {
        let codec = ffmpeg::encoder::find_by_name(CODEC).ok_or(Error::NotFound(CODEC))?;

        let mut encoder = ffmpeg::codec::Context::new_with_codec(codec)
            .encoder()
            .video()
            .map_err(Error::Open)?;

        let frame_rate = i32::from(frame_rate);

        encoder.set_width(width);
        encoder.set_height(height);
        encoder.set_format(PIXEL_FORMAT);
        encoder.set_time_base((1, frame_rate));
        encoder.set_frame_rate(Some((frame_rate, 1)));
        encoder.set_gop(keyframe_interval);
        encoder.set_max_b_frames(0);
        encoder.set_bit_rate(0);

        let mut options = ffmpeg::Dictionary::new();
        options.set("preset", PRESET);
        options.set("tune", TUNE);
        options.set("crf", CRF);

        let encoder = encoder.open_with(options).map_err(Error::Open)?;

        Ok(Self {
            encoder,
            packet: ffmpeg::Packet::empty(),
        })
    }

    /// The bytes are lent straight from the encoder's packet rather than copied
    /// out, so they only live for the call.
    ///
    /// With no lookahead and no B-frames that is exactly one packet per frame,
    /// but the encoder API does not promise it, so nothing here assumes it.
    pub fn encode<E: From<Error>>(
        &mut self,
        frame: &ffmpeg::frame::Video,
        mut emit: impl FnMut(bool, &[u8]) -> Result<(), E>,
    ) -> Result<(), E> {
        self.encoder.send_frame(frame).map_err(Error::Encode)?;

        loop {
            match self.encoder.receive_packet(&mut self.packet) {
                Ok(()) => emit(
                    self.packet.is_key(),
                    self.packet.data().ok_or(Error::PacketEmpty)?,
                )?,
                Err(ffmpeg::Error::Other {
                    errno: ffmpeg::error::EAGAIN,
                }) => return Ok(()),
                Err(error) => return Err(Error::Encode(error).into()),
            }
        }
    }
}
