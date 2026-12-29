//! OpenEXR scanline files: 16-bit half and 32-bit float channels, ZIP
//! compressed. Layers are channels named `layer.channel`, which every
//! compositing package reads.

use crate::IoError;
use crate::deflate::{zlib_compress, zlib_decompress};
use std::collections::BTreeMap;
use wurld_core::Image;

fn error(message: impl Into<String>) -> IoError {
    IoError::Format {
        format: "exr",
        message: message.into(),
    }
}

/// How a channel is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    /// 16-bit float: enough for colour.
    Half,
    /// 32-bit float: for depth, ids and anything that must be exact.
    Float,
}

/// One channel of an image: `width * height` values, row by row from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    /// `R`, `G`, `B`, `A` for the main image; `layer.R` and so on for others.
    pub name: String,
    pub sample: Sample,
    pub data: Vec<f32>,
}

/// A decoded file.
#[derive(Clone, Debug, PartialEq)]
pub struct Exr {
    pub width: u32,
    pub height: u32,
    pub channels: BTreeMap<String, Vec<f32>>,
}

impl Exr {
    /// The channels `prefix.R`, `.G`, `.B` (or `R`, `G`, `B` for an empty prefix) as an image.
    pub fn image(&self, layer: &str) -> Option<Image> {
        let name = |c: &str| {
            if layer.is_empty() {
                c.to_owned()
            } else {
                format!("{layer}.{c}")
            }
        };
        let (r, g, b) = (
            self.channels.get(&name("R"))?,
            self.channels.get(&name("G"))?,
            self.channels.get(&name("B"))?,
        );
        let a = self.channels.get(&name("A"));
        Some(Image {
            width: self.width,
            height: self.height,
            pixels: (0..r.len())
                .map(|i| [r[i], g[i], b[i], a.map_or(1.0, |a| a[i])])
                .collect(),
        })
    }
}

pub fn f32_to_half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let mantissa = bits & 0x007f_ffff;
    if exponent == 255 {
        return sign | 0x7c00 | if mantissa != 0 { 0x200 } else { 0 };
    }
    let e = exponent - 127 + 15;
    if e >= 31 {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        // Subnormal: shift the mantissa (with its hidden bit) into place, rounding to nearest even.
        let m = mantissa | 0x0080_0000;
        let shift = (14 - e) as u32;
        let half = m >> shift;
        let rest = m & ((1 << shift) - 1);
        let mid = 1 << (shift - 1);
        return sign | (half + u32::from(rest > mid || (rest == mid && half & 1 == 1))) as u16;
    }
    let half = ((e as u32) << 10) | (mantissa >> 13);
    let rest = mantissa & 0x1fff;
    // Rounding up may carry into the exponent, which is still the right answer.
    sign | (half + u32::from(rest > 0x1000 || (rest == 0x1000 && half & 1 == 1))) as u16
}

pub fn half_to_f32(half: u16) -> f32 {
    let sign = ((half & 0x8000) as u32) << 16;
    let exponent = ((half >> 10) & 0x1f) as u32;
    let mantissa = (half & 0x3ff) as u32;
    let bits = match (exponent, mantissa) {
        (0, 0) => sign,
        (0, m) => {
            let shift = m.leading_zeros() - 21;
            sign | ((113 - shift) << 23) | ((m << (shift + 13)) & 0x007f_ffff)
        }
        (31, m) => sign | 0x7f80_0000 | (m << 13),
        (e, m) => sign | ((e + 112) << 23) | (m << 13),
    };
    f32::from_bits(bits)
}

fn attribute(out: &mut Vec<u8>, name: &str, kind: &str, data: &[u8]) {
    out.extend(name.as_bytes());
    out.push(0);
    out.extend(kind.as_bytes());
    out.push(0);
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
}

const LINES_PER_BLOCK: usize = 16;

/// Encodes channels to a single-part scanline file.
pub fn encode(width: u32, height: u32, channels: &[Channel]) -> Result<Vec<u8>, IoError> {
    let count = width as usize * height as usize;
    if width == 0 || height == 0 || channels.is_empty() {
        return Err(error("an image needs a size and at least one channel"));
    }
    if let Some(bad) = channels.iter().find(|c| c.data.len() != count) {
        return Err(error(format!("channel `{}` does not match the image size", bad.name)));
    }
    // The format wants channels in alphabetical order.
    let mut order: Vec<&Channel> = channels.iter().collect();
    order.sort_by(|a, b| a.name.cmp(&b.name));
    if order.windows(2).any(|w| w[0].name == w[1].name) {
        return Err(error("two channels share a name"));
    }

    let mut out = vec![0x76, 0x2f, 0x31, 0x01, 2, 0, 0, 0];
    let mut list = Vec::new();
    for channel in &order {
        list.extend(channel.name.as_bytes());
        list.push(0);
        list.extend(
            match channel.sample {
                Sample::Half => 1u32,
                Sample::Float => 2u32,
            }
            .to_le_bytes(),
        );
        list.extend([0u8; 4]); // linear flag and padding
        list.extend(1u32.to_le_bytes());
        list.extend(1u32.to_le_bytes());
    }
    list.push(0);
    attribute(&mut out, "channels", "chlist", &list);
    attribute(&mut out, "compression", "compression", &[3]);
    let mut window = Vec::new();
    for v in [0, 0, width as i32 - 1, height as i32 - 1] {
        window.extend(v.to_le_bytes());
    }
    attribute(&mut out, "dataWindow", "box2i", &window);
    attribute(&mut out, "displayWindow", "box2i", &window);
    attribute(&mut out, "lineOrder", "lineOrder", &[0]);
    attribute(&mut out, "pixelAspectRatio", "float", &1.0f32.to_le_bytes());
    attribute(&mut out, "screenWindowCenter", "v2f", &[0u8; 8]);
    attribute(&mut out, "screenWindowWidth", "float", &1.0f32.to_le_bytes());
    out.push(0);

    let blocks = (height as usize).div_ceil(LINES_PER_BLOCK);
    let table = out.len();
    out.resize(table + blocks * 8, 0);
    let w = width as usize;
    for block in 0..blocks {
        let first = block * LINES_PER_BLOCK;
        let last = (first + LINES_PER_BLOCK).min(height as usize);
        let mut raw = Vec::new();
        for y in first..last {
            for channel in &order {
                let row = &channel.data[y * w..(y + 1) * w];
                match channel.sample {
                    Sample::Half => row.iter().for_each(|&v| raw.extend(f32_to_half(v).to_le_bytes())),
                    Sample::Float => row.iter().for_each(|&v| raw.extend(v.to_le_bytes())),
                }
            }
        }
        // Reorder bytes (even ones, then odd ones) and store differences: floats compress far better so.
        let half = raw.len().div_ceil(2);
        let mut shuffled = vec![0u8; raw.len()];
        for (i, &byte) in raw.iter().enumerate() {
            shuffled[if i % 2 == 0 { i / 2 } else { half + i / 2 }] = byte;
        }
        let mut previous = shuffled[0];
        for byte in shuffled.iter_mut().skip(1) {
            let current = *byte;
            *byte = current.wrapping_sub(previous).wrapping_add(128);
            previous = current;
        }
        let packed = zlib_compress(&shuffled);
        let data = if packed.len() < raw.len() { &packed } else { &raw };
        let offset = out.len() as u64;
        out[table + block * 8..table + block * 8 + 8].copy_from_slice(&offset.to_le_bytes());
        out.extend((first as i32).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
    }
    Ok(out)
}

/// An image as linear half-float OpenEXR bytes (R, G, B, A).
pub fn encode_exr(image: &Image) -> Result<Vec<u8>, IoError> {
    encode(image.width, image.height, &rgba_channels("", image, true))
}

/// The channels of an image under a layer name (empty for the main image).
pub fn rgba_channels(layer: &str, image: &Image, alpha: bool) -> Vec<Channel> {
    let names: &[&str] = if alpha { &["R", "G", "B", "A"] } else { &["R", "G", "B"] };
    names
        .iter()
        .enumerate()
        .map(|(k, c)| Channel {
            name: if layer.is_empty() {
                (*c).to_owned()
            } else {
                format!("{layer}.{c}")
            },
            sample: Sample::Half,
            data: image.pixels.iter().map(|p| p[k]).collect(),
        })
        .collect()
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], IoError> {
        let slice = self
            .bytes
            .get(self.pos..self.pos + n)
            .ok_or_else(|| error("the file is cut short"))?;
        self.pos += n;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32, IoError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("four bytes")))
    }

    fn string(&mut self) -> Result<&'a str, IoError> {
        let rest = &self.bytes[self.pos.min(self.bytes.len())..];
        let end = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| error("unterminated string"))?;
        self.pos += end + 1;
        std::str::from_utf8(&rest[..end]).map_err(|_| error("a name is not text"))
    }
}

/// Decodes a single-part scanline file with no, ZIPS or ZIP compression.
pub fn decode(bytes: &[u8]) -> Result<Exr, IoError> {
    let mut r = Reader { bytes, pos: 0 };
    if r.take(4)? != [0x76, 0x2f, 0x31, 0x01] {
        return Err(error("not an OpenEXR file"));
    }
    let version = r.u32()?;
    if version & 0xff != 2 || version & 0x1a00 != 0 {
        return Err(error("only single-part scanline files are supported"));
    }
    let mut channels: Vec<(String, u32)> = Vec::new();
    let mut compression = 0u8;
    let mut window = [0i32; 4];
    loop {
        let name = r.string()?;
        if name.is_empty() {
            break;
        }
        let _kind = r.string()?;
        let size = r.u32()? as usize;
        let data = r.take(size)?;
        match name {
            "channels" => {
                let mut c = Reader { bytes: data, pos: 0 };
                loop {
                    let name = c.string()?;
                    if name.is_empty() {
                        break;
                    }
                    let kind = c.u32()?;
                    c.take(4)?;
                    let (xs, ys) = (c.u32()?, c.u32()?);
                    if xs != 1 || ys != 1 {
                        return Err(error("subsampled channels are not supported"));
                    }
                    channels.push((name.to_owned(), kind));
                }
            }
            "compression" => compression = *data.first().ok_or_else(|| error("empty compression"))?,
            "dataWindow" if size == 16 => {
                for (k, slot) in window.iter_mut().enumerate() {
                    *slot = i32::from_le_bytes(data[k * 4..k * 4 + 4].try_into().expect("four bytes"));
                }
            }
            _ => {}
        }
    }
    let lines = match compression {
        0 | 2 => 1,
        3 => LINES_PER_BLOCK,
        other => return Err(error(format!("compression {other} is not supported"))),
    };
    let (width, height) = (
        (window[2] - window[0] + 1) as usize,
        (window[3] - window[1] + 1) as usize,
    );
    if channels.is_empty() || width == 0 || height == 0 || width > 1 << 16 || height > 1 << 16 {
        return Err(error("bad header"));
    }
    let bytes_per_pixel: usize = channels.iter().map(|(_, kind)| if *kind == 1 { 2 } else { 4 }).sum();
    let mut out: Vec<Vec<f32>> = vec![vec![0.0; width * height]; channels.len()];
    let blocks = height.div_ceil(lines);
    r.take(blocks * 8)?;
    for _ in 0..blocks {
        let y = (r.u32()? as i32 - window[1]) as usize;
        let size = r.u32()? as usize;
        let data = r.take(size)?;
        let rows = lines.min(height.saturating_sub(y));
        let expected = rows * width * bytes_per_pixel;
        let raw = if compression == 0 || size == expected {
            data.to_vec()
        } else {
            let mut shuffled = zlib_decompress(data)?;
            if shuffled.len() != expected {
                return Err(error("a block has the wrong size"));
            }
            for i in 1..shuffled.len() {
                shuffled[i] = shuffled[i - 1].wrapping_add(shuffled[i]).wrapping_sub(128);
            }
            let half = expected.div_ceil(2);
            (0..expected)
                .map(|i| shuffled[if i % 2 == 0 { i / 2 } else { half + i / 2 }])
                .collect()
        };
        if raw.len() != expected {
            return Err(error("a block has the wrong size"));
        }
        let mut pos = 0;
        for row in y..y + rows {
            for (channel, (_, kind)) in channels.iter().enumerate() {
                for x in 0..width {
                    out[channel][row * width + x] = match kind {
                        0 => {
                            pos += 4;
                            u32::from_le_bytes(raw[pos - 4..pos].try_into().expect("four bytes")) as f32
                        }
                        1 => {
                            pos += 2;
                            half_to_f32(u16::from_le_bytes([raw[pos - 2], raw[pos - 1]]))
                        }
                        _ => {
                            pos += 4;
                            f32::from_le_bytes(raw[pos - 4..pos].try_into().expect("four bytes"))
                        }
                    };
                }
            }
        }
    }
    Ok(Exr {
        width: width as u32,
        height: height as u32,
        channels: channels.into_iter().map(|(name, _)| name).zip(out).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_round_trip_and_round_correctly() {
        for (value, bits) in [
            (0.0f32, 0u16),
            (1.0, 0x3c00),
            (-2.0, 0xc000),
            (65504.0, 0x7bff),
            (f32::INFINITY, 0x7c00),
            (1e9, 0x7c00),
            (5.960_464_5e-8, 1),
        ] {
            assert_eq!(f32_to_half(value), bits, "{value}");
        }
        for bits in (0..0x7c00u16).step_by(7) {
            assert_eq!(f32_to_half(half_to_f32(bits)), bits);
            assert_eq!(f32_to_half(-half_to_f32(bits)), bits | 0x8000);
        }
        assert!(half_to_f32(0x7e00).is_nan());
        // One part in 2048 is the precision of a half.
        assert!((half_to_f32(f32_to_half(0.1234)) - 0.1234).abs() < 0.1234 / 2048.0);
    }

    #[test]
    fn layers_round_trip() {
        let (width, height) = (37u32, 41u32);
        let n = (width * height) as usize;
        let mut image = Image::new(width, height);
        for (i, p) in image.pixels.iter_mut().enumerate() {
            *p = [i as f32 / n as f32, 0.5, (i % 7) as f32 * 3.0, 1.0];
        }
        let mut channels = rgba_channels("", &image, true);
        channels.extend(rgba_channels("albedo", &image, false));
        let depth: Vec<f32> = (0..n)
            .map(|i| if i % 5 == 0 { f32::INFINITY } else { i as f32 * 0.37 })
            .collect();
        channels.push(Channel {
            name: "depth.Z".into(),
            sample: Sample::Float,
            data: depth.clone(),
        });
        let bytes = encode(width, height, &channels).unwrap();
        let back = decode(&bytes).unwrap();
        assert_eq!((back.width, back.height), (width, height));
        assert_eq!(back.channels.len(), 8);
        assert_eq!(back.channels["depth.Z"], depth, "32-bit channels are exact");
        let main = back.image("").unwrap();
        for (a, b) in main.pixels.iter().zip(&image.pixels) {
            for k in 0..4 {
                assert!((a[k] - b[k]).abs() <= b[k].abs() / 1024.0 + 1e-6);
            }
        }
        assert!(back.image("albedo").is_some() && back.image("missing").is_none());
        // Smooth data compresses.
        assert!(bytes.len() < n * (7 * 2 + 4));
        assert_eq!(decode(&encode_exr(&image).unwrap()).unwrap().channels.len(), 4);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(decode(b"not an exr").is_err());
        assert!(
            encode(
                2,
                2,
                &[Channel {
                    name: "R".into(),
                    sample: Sample::Half,
                    data: vec![0.0; 3]
                }]
            )
            .is_err()
        );
        let image = Image::new(4, 4);
        let bytes = encode_exr(&image).unwrap();
        assert!(decode(&bytes[..bytes.len() - 5]).is_err());
    }
}
