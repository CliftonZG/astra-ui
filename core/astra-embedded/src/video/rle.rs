//! Zero-allocation run-length encoded RGB565 video codec for `#![no_std]` targets.

use super::{validate_strip_args, EmbeddedVideoDecoder, EmbeddedVideoFormat, VideoDecodeError};

/// Encodes one raw big-endian RGB565 frame into a length-prefixed RLE frame in `dst`.
///
/// Format: `[u32_le payload_bytes]` followed by 3-byte packets `[run_len: 1..=255, hi, lo]`.
/// Returns total bytes written to `dst`.
pub fn encode_rle_rgb565_frame(
    raw_rgb565: &[u8],
    dst: &mut [u8],
) -> Result<usize, VideoDecodeError> {
    if !raw_rgb565.len().is_multiple_of(2) {
        return Err(VideoDecodeError::CorruptStream);
    }
    if dst.len() < 4 {
        return Err(VideoDecodeError::BufferTooSmall {
            required: 4,
            available: dst.len(),
        });
    }
    let mut out_pos = 4usize;
    let mut i = 0usize;
    while i < raw_rgb565.len() {
        let hi = raw_rgb565[i];
        let lo = raw_rgb565[i + 1];
        let mut run = 1u8;
        i += 2;
        while i < raw_rgb565.len() && run < u8::MAX && raw_rgb565[i] == hi && raw_rgb565[i + 1] == lo
        {
            run += 1;
            i += 2;
        }
        if out_pos + 3 > dst.len() {
            return Err(VideoDecodeError::BufferTooSmall {
                required: out_pos + 3,
                available: dst.len(),
            });
        }
        dst[out_pos] = run;
        dst[out_pos + 1] = hi;
        dst[out_pos + 2] = lo;
        out_pos += 3;
    }
    let payload_len = (out_pos - 4) as u32;
    dst[0..4].copy_from_slice(&payload_len.to_le_bytes());
    Ok(out_pos)
}

/// Convenience encoder for `std` tooling and tests that packs multiple raw RGB565 frames.
#[cfg(feature = "std")]
pub fn encode_rle_rgb565_stream(frames: &[&[u8]]) -> Result<Vec<u8>, VideoDecodeError> {
    let mut out = Vec::new();
    for frame in frames {
        let max_len = 4 + (frame.len() / 2) * 3;
        let start = out.len();
        out.resize(start + max_len, 0);
        let written = encode_rle_rgb565_frame(frame, &mut out[start..])?;
        out.truncate(start + written);
    }
    Ok(out)
}

/// Zero-allocation decoder for length-prefixed run-length encoded RGB565 streams.
#[derive(Debug, Clone, Copy)]
pub struct RleRgb565VideoDecoder<'a> {
    data: &'a [u8],
    width: u16,
    height: u16,
    fps_num: u32,
    fps_den: u32,
    frame_count: u32,
}

impl<'a> RleRgb565VideoDecoder<'a> {
    /// Validates frame boundaries and constructs a zero-alloc RLE RGB565 decoder.
    pub fn new(
        data: &'a [u8],
        width: u16,
        height: u16,
        fps_num: u32,
        fps_den: u32,
    ) -> Result<Self, VideoDecodeError> {
        if width == 0 || height == 0 || fps_num == 0 || fps_den == 0 {
            return Err(VideoDecodeError::CorruptStream);
        }
        let mut cursor = 0usize;
        let mut count = 0u32;
        while cursor < data.len() {
            let hdr = data
                .get(cursor..cursor + 4)
                .ok_or(VideoDecodeError::TruncatedData)?;
            let payload_len = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as usize;
            if !payload_len.is_multiple_of(3) {
                return Err(VideoDecodeError::CorruptStream);
            }
            let next = cursor + 4 + payload_len;
            if next > data.len() {
                return Err(VideoDecodeError::TruncatedData);
            }
            cursor = next;
            count += 1;
        }
        if count == 0 {
            return Err(VideoDecodeError::TruncatedData);
        }
        Ok(Self {
            data,
            width,
            height,
            fps_num,
            fps_den,
            frame_count: count,
        })
    }

    fn frame_payload(&self, frame_idx: u32) -> Result<&'a [u8], VideoDecodeError> {
        let mut cursor = 0usize;
        for idx in 0..=frame_idx {
            let hdr = self
                .data
                .get(cursor..cursor + 4)
                .ok_or(VideoDecodeError::TruncatedData)?;
            let len = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as usize;
            let payload = self
                .data
                .get(cursor + 4..cursor + 4 + len)
                .ok_or(VideoDecodeError::TruncatedData)?;
            if idx == frame_idx {
                return Ok(payload);
            }
            cursor += 4 + len;
        }
        Err(VideoDecodeError::TruncatedData)
    }
}

impl EmbeddedVideoDecoder for RleRgb565VideoDecoder<'_> {
    fn format(&self) -> EmbeddedVideoFormat {
        EmbeddedVideoFormat::RleRgb565
    }
    fn width(&self) -> u16 {
        self.width
    }
    fn height(&self) -> u16 {
        self.height
    }
    fn fps_num(&self) -> u32 {
        self.fps_num
    }
    fn fps_den(&self) -> u32 {
        self.fps_den
    }
    fn frame_count(&self) -> u32 {
        self.frame_count
    }

    fn decode_strip(
        &mut self,
        frame_idx: u32,
        strip_y: u16,
        strip_h: u16,
        dst_rgb565: &mut [u8],
    ) -> Result<usize, VideoDecodeError> {
        let strip_bytes = validate_strip_args(
            frame_idx,
            self.frame_count,
            self.width,
            self.height,
            strip_y,
            strip_h,
            dst_rgb565.len(),
        )?;
        let payload = self.frame_payload(frame_idx)?;
        let start_px = usize::from(strip_y) * usize::from(self.width);
        let end_px = start_px + usize::from(strip_h) * usize::from(self.width);
        let mut px_cursor = 0usize;

        for packet in payload.as_chunks::<3>().0 {
            let run = usize::from(packet[0]);
            if run == 0 {
                return Err(VideoDecodeError::CorruptStream);
            }
            let run_end = px_cursor + run;
            if run_end > start_px && px_cursor < end_px {
                let copy_start = px_cursor.max(start_px);
                let copy_end = run_end.min(end_px);
                for px in copy_start..copy_end {
                    let off = (px - start_px) * 2;
                    dst_rgb565[off] = packet[1];
                    dst_rgb565[off + 1] = packet[2];
                }
            }
            px_cursor = run_end;
            if px_cursor >= end_px {
                return Ok(strip_bytes);
            }
        }
        Err(VideoDecodeError::TruncatedData)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::encode_rgb565_be;

    #[test]
    fn rle_rgb565_roundtrip_and_strip_decode() {
        let mut frame = [0u8; 8 * 4 * 2];
        let c1 = encode_rgb565_be(16, 200, 32);
        let c2 = encode_rgb565_be(240, 20, 180);
        for (i, px) in frame.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            px.copy_from_slice(if i < 16 { &c1 } else { &c2 });
        }

        let mut encoded = [0u8; 64];
        let enc_len = encode_rle_rgb565_frame(&frame, &mut encoded).unwrap();
        assert!(enc_len < frame.len());

        let mut decoder = RleRgb565VideoDecoder::new(&encoded[..enc_len], 8, 4, 25, 1).unwrap();
        let mut strip = [0u8; 8 * 2 * 2];
        let n = decoder.decode_strip(0, 1, 2, &mut strip).unwrap();
        assert_eq!(n, 32);
        assert_eq!(&strip[..16], &frame[16..32]);
        assert_eq!(&strip[16..32], &frame[32..48]);
    }
}
