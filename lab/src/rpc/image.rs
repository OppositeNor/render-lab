//! Images for `read`: a frame as PNG or raw RGBA, base64 for the JSON transport, and a box-filter downscale so an
//! agent can ask for a smaller picture. Nothing here touches the GPU.

use anyhow::{Context, Result, bail};

/// How `read` encodes the image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// A PNG, as `home --snapshot` writes one.
    Png,
    /// The RGBA8 rows, without a header.
    Raw,
}

impl Format {
    pub fn parse(name: &str) -> Option<Format> {
        Some(match name {
            "png" => Format::Png,
            "raw" => Format::Raw,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Raw => "raw",
        }
    }
}

/// The longest side an image may be asked for: bigger is a client error, not a huge allocation.
pub const MAX_SIDE: u32 = 8192;

/// The image encoded for the transport: base64 of its bytes, and its size after any downscale.
pub fn encode(
    rgba: &[u8],
    size: [u32; 2],
    format: Format,
    max_side: Option<u32>,
) -> Result<(String, [u32; 2])> {
    let (rgba, size) = match max_side {
        Some(max_side) => resize(rgba, size, max_side),
        None => (rgba.to_vec(), size),
    };
    match format {
        Format::Png => Ok((
            base64(&crate::readback::png_bytes(size[0], size[1], &rgba)?),
            size,
        )),
        Format::Raw => Ok((base64(&rgba), size)),
    }
}

/// `rgba`, a `size` frame, downscaled (never up) so its longest side is at most `max_side`: a box average of
/// the source texels each destination texel covers. Alpha included; the frame's alpha is opaque.
pub fn resize(rgba: &[u8], size: [u32; 2], max_side: u32) -> (Vec<u8>, [u32; 2]) {
    let max_side = max_side.max(1);
    let long = size[0].max(size[1]).max(1);
    if long <= max_side || size[0] == 0 || size[1] == 0 {
        return (rgba.to_vec(), size);
    }
    let scale = max_side as f64 / long as f64;
    let width = ((size[0] as f64 * scale).round() as u32).clamp(1, max_side);
    let height = ((size[1] as f64 * scale).round() as u32).clamp(1, max_side);
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    let span = |i: u32, count: u32, out: u32| -> (u32, u32) {
        let start = ((i as f64 * count as f64) / out as f64).floor() as u32;
        let end =
            ((((i + 1) as f64 * count as f64) / out as f64).ceil() as u32).clamp(start + 1, count);
        (start.min(count - 1), end)
    };
    for y in 0..height {
        let (y0, y1) = span(y, size[1], height);
        for x in 0..width {
            let (x0, x1) = span(x, size[0], width);
            let mut sums = [0u64; 4];
            for sy in y0..y1 {
                let row = ((sy * size[0] + x0) * 4) as usize;
                let texels = rgba[row..row + ((x1 - x0) * 4) as usize].as_chunks::<4>().0;
                for texel in texels {
                    for (sum, value) in sums.iter_mut().zip(texel) {
                        *sum += u64::from(*value);
                    }
                }
            }
            let count = u64::from((x1 - x0) * (y1 - y0));
            for sum in sums {
                out.push(((sum + count / 2) / count) as u8);
            }
        }
    }
    (out, [width, height])
}

/// The standard base64 of `data`, padded. The transport needs no decoder: clients decode what the server
/// sends.
/// A PNG's pixels as RGBA, rows from the top, and its size.
pub fn decode_png(bytes: &[u8]) -> Result<(Vec<u8>, [u32; 2])> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let mut out = vec![0; reader.output_buffer_size().context("a PNG too large")?];
    let info = reader.next_frame(&mut out)?;
    out.truncate(info.buffer_size());
    // Grey and RGB pixels gain the channels RGBA has; an alpha is kept.
    let rgba = match info.color_type {
        png::ColorType::Rgba => out,
        png::ColorType::Rgb => out
            .chunks(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => out
            .chunks(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => out.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => anyhow::bail!("an indexed PNG was not expanded"),
    };
    Ok((rgba, [info.width, info.height]))
}

pub fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let bytes = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let packed = (u32::from(bytes[0]) << 16) | (u32::from(bytes[1]) << 8) | u32::from(bytes[2]);
        out.push(ALPHABET[(packed >> 18) as usize & 63] as char);
        out.push(ALPHABET[(packed >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(packed >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[packed as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Parses `maxSide` from a request: at most [`MAX_SIDE`], at least one.
pub fn parse_max_side(value: Option<i64>) -> Result<Option<u32>> {
    let Some(value) = value else {
        return Ok(None);
    };
    let side = u32::try_from(value).context("maxSide is a positive whole number")?;
    if !(1..=MAX_SIDE).contains(&side) {
        bail!("maxSide is 1 to {MAX_SIDE}");
    }
    Ok(Some(side))
}

/// The frame's rectangle in a `read` result, as `[x, y, width, height]`.
pub fn rect(size: [u32; 2], rect: [u32; 4]) -> serde_json::Value {
    serde_json::json!({"x": rect[0], "y": rect[1], "width": rect[2], "height": rect[3], "frame": [size[0], size[1]]})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
        assert_eq!(base64(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn a_uniform_frame_stays_uniform() {
        let frame = [10u8, 20, 30, 255].repeat(16);
        let (out, size) = resize(&frame, [4, 4], 2);
        assert_eq!(size, [2, 2]);
        assert_eq!(out, [10u8, 20, 30, 255].repeat(4));
    }

    #[test]
    fn upscale_is_refused() {
        let frame = [1u8, 2, 3, 4].repeat(4);
        let (out, size) = resize(&frame, [2, 2], 8);
        assert_eq!(size, [2, 2]);
        assert_eq!(out, frame);
    }

    #[test]
    fn a_row_downscales_by_a_box_average() {
        let frame = [0u8, 0, 0, 0, 30, 0, 0, 0, 60, 0, 0, 0];
        let (out, size) = resize(&frame, [3, 1], 2);
        assert_eq!(size, [2, 1]);
        assert_eq!(out, [15u8, 0, 0, 0, 45, 0, 0, 0]);
    }

    #[test]
    fn a_png_reads_back_as_its_pixels() {
        let rgba = [1u8, 2, 3, 255, 4, 5, 6, 255];
        let bytes = crate::readback::png_bytes(2, 1, &rgba).expect("a PNG");
        let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        let mut reader = decoder.read_info().expect("a PNG header");
        let mut out = vec![0; reader.output_buffer_size().expect("a PNG size")];
        let info = reader.next_frame(&mut out).expect("a frame");
        assert_eq!((info.width, info.height), (2, 1));
        assert_eq!(&out[..8], &rgba);
    }

    #[test]
    fn max_side_is_bounded() {
        assert_eq!(parse_max_side(None).unwrap(), None);
        assert_eq!(parse_max_side(Some(640)).unwrap(), Some(640));
        assert!(parse_max_side(Some(0)).is_err());
        assert!(parse_max_side(Some(MAX_SIDE as i64 + 1)).is_err());
        assert!(parse_max_side(Some(-2)).is_err());
    }

    #[test]
    fn formats_parse_their_names() {
        assert_eq!(Format::parse("png"), Some(Format::Png));
        assert_eq!(Format::parse("raw"), Some(Format::Raw));
        assert_eq!(Format::parse("jpg"), None);
    }
}
