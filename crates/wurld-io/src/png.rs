//! PNG encoding and decoding (8 and 16 bit, no interlacing).

use crate::IoError;
use crate::deflate::{crc32, zlib_compress, zlib_decompress};
use wurld_core::Image;

fn error(message: impl Into<String>) -> IoError {
    IoError::Format {
        format: "png",
        message: message.into(),
    }
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(data);
    let crc = crc32(&out[start..]);
    out.extend(crc.to_be_bytes());
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (pa, pb, pc) = (
        (b as i32 - c as i32).abs(),
        (a as i32 - c as i32).abs(),
        (a as i32 + b as i32 - 2 * c as i32).abs(),
    );
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Encodes 8-bit samples with `channels` per pixel (1 grey, 2 grey + alpha, 3 RGB, 4 RGBA).
pub fn encode_png8(width: u32, height: u32, channels: usize, data: &[u8]) -> Result<Vec<u8>, IoError> {
    let stride = width as usize * channels;
    if !(1..=4).contains(&channels) || data.len() != stride * height as usize || width == 0 || height == 0 {
        return Err(error("the pixel data does not match the size"));
    }
    let mut raw = Vec::with_capacity((stride + 1) * height as usize);
    let zero = vec![0u8; stride];
    let mut candidates = vec![vec![0u8; stride]; 5];
    for y in 0..height as usize {
        let row = &data[y * stride..(y + 1) * stride];
        let above = if y == 0 {
            &zero[..]
        } else {
            &data[(y - 1) * stride..y * stride]
        };
        for i in 0..stride {
            let a = if i >= channels { row[i - channels] } else { 0 };
            let b = above[i];
            let c = if i >= channels { above[i - channels] } else { 0 };
            candidates[0][i] = row[i];
            candidates[1][i] = row[i].wrapping_sub(a);
            candidates[2][i] = row[i].wrapping_sub(b);
            candidates[3][i] = row[i].wrapping_sub(((a as u16 + b as u16) / 2) as u8);
            candidates[4][i] = row[i].wrapping_sub(paeth(a, b, c));
        }
        let cost = |v: &Vec<u8>| v.iter().map(|&b| (b as i8).unsigned_abs() as u32).sum::<u32>();
        let best = (0..5).min_by_key(|&k| cost(&candidates[k])).expect("five filters");
        raw.push(best as u8);
        raw.extend(&candidates[best]);
    }
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, [0, 0, 4, 2, 6][channels], 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"sRGB", &[0]);
    chunk(&mut out, b"IDAT", &zlib_compress(&raw));
    chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

/// An image as 8-bit sRGB PNG bytes, clamped, without tone mapping. Alpha is
/// written only when some pixel is not opaque.
pub fn encode_png(image: &Image) -> Result<Vec<u8>, IoError> {
    let rgba = image.to_srgb8();
    if image.pixels.iter().all(|p| p[3] >= 1.0) {
        let rgb: Vec<u8> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        encode_png8(image.width, image.height, 3, &rgb)
    } else {
        encode_png8(image.width, image.height, 4, &rgba)
    }
}

/// A decoded PNG: 8-bit RGBA, row by row from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Png {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Png {
    /// The image in linear floats.
    pub fn to_image(&self) -> Image {
        let table: Vec<f32> = (0..256)
            .map(|i| {
                let s = i as f32 / 255.0;
                if s <= 0.04045 {
                    s / 12.92
                } else {
                    wurld_core::math::pow((s + 0.055) / 1.055, 2.4)
                }
            })
            .collect();
        Image {
            width: self.width,
            height: self.height,
            pixels: self
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| {
                    [
                        table[p[0] as usize],
                        table[p[1] as usize],
                        table[p[2] as usize],
                        p[3] as f32 / 255.0,
                    ]
                })
                .collect(),
        }
    }
}

pub fn decode_png(bytes: &[u8]) -> Result<Png, IoError> {
    if bytes.len() < 8 || bytes[..8] != [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a] {
        return Err(error("not a PNG file"));
    }
    let (mut width, mut height, mut depth, mut colour) = (0u32, 0u32, 0u8, 0u8);
    let mut palette: Vec<u8> = Vec::new();
    let mut transparency: Vec<u8> = Vec::new();
    let mut packed = Vec::new();
    let mut pos = 8;
    while pos + 8 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let data = bytes
            .get(pos + 8..pos + 8 + len)
            .ok_or_else(|| error("a chunk is cut short"))?;
        match kind {
            b"IHDR" if len >= 13 => {
                width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                depth = data[8];
                colour = data[9];
                if data[12] != 0 {
                    return Err(error("interlaced files are not supported"));
                }
            }
            b"PLTE" => palette = data.to_vec(),
            b"tRNS" => transparency = data.to_vec(),
            b"IDAT" => packed.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        pos += 12 + len;
    }
    let channels = match colour {
        0 | 3 => 1,
        4 => 2,
        2 => 3,
        6 => 4,
        _ => return Err(error("unknown colour type")),
    };
    if width == 0 || height == 0 || !matches!(depth, 1 | 2 | 4 | 8 | 16) {
        return Err(error("bad header"));
    }
    let bpp = (channels * depth as usize).div_ceil(8);
    let stride = (width as usize * channels * depth as usize).div_ceil(8);
    let mut raw = zlib_decompress(&packed)?;
    if raw.len() < (stride + 1) * height as usize {
        return Err(error("the pixel data is cut short"));
    }
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    let mut above = vec![0u8; stride];
    for y in 0..height as usize {
        let (filter, row) = raw[y * (stride + 1)..(y + 1) * (stride + 1)]
            .split_first_mut()
            .expect("rows are not empty");
        for i in 0..stride {
            let a = if i >= bpp { row[i - bpp] } else { 0 };
            let b = above[i];
            let c = if i >= bpp { above[i - bpp] } else { 0 };
            row[i] = row[i].wrapping_add(match *filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                4 => paeth(a, b, c),
                _ => return Err(error("unknown filter")),
            });
        }
        let sample = |x: usize, channel: usize| -> u8 {
            let i = x * channels + channel;
            match depth {
                8 => row[i],
                16 => row[i * 2],
                _ => {
                    let bit = i * depth as usize;
                    let v = (row[bit / 8] >> (8 - depth as usize - bit % 8)) & ((1 << depth) - 1);
                    if colour == 3 {
                        v
                    } else {
                        (v as u32 * 255 / ((1 << depth) - 1)) as u8
                    }
                }
            }
        };
        for x in 0..width as usize {
            let pixel = match colour {
                0 => {
                    let g = sample(x, 0);
                    [g, g, g, 255]
                }
                4 => {
                    let g = sample(x, 0);
                    [g, g, g, sample(x, 1)]
                }
                2 => [sample(x, 0), sample(x, 1), sample(x, 2), 255],
                6 => [sample(x, 0), sample(x, 1), sample(x, 2), sample(x, 3)],
                _ => {
                    let i = sample(x, 0) as usize;
                    let rgb = palette
                        .get(i * 3..i * 3 + 3)
                        .ok_or_else(|| error("bad palette index"))?;
                    [rgb[0], rgb[1], rgb[2], transparency.get(i).copied().unwrap_or(255)]
                }
            };
            rgba.extend(pixel);
        }
        above.copy_from_slice(row);
    }
    Ok(Png { width, height, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_rgb_and_rgba() {
        let mut image = Image::new(37, 21);
        for y in 0..21 {
            for x in 0..37 {
                image.set(x, y, [x as f32 / 36.0, y as f32 / 20.0, 0.25, 1.0]);
            }
        }
        let png = decode_png(&encode_png(&image).unwrap()).unwrap();
        assert_eq!((png.width, png.height), (37, 21));
        assert_eq!(png.rgba, image.to_srgb8());
        let back = png.to_image();
        assert!((back.get(18, 10)[0] - 0.5).abs() < 0.01);

        image.set(3, 4, [1.0, 0.0, 0.0, 0.5]);
        let bytes = encode_png(&image).unwrap();
        assert_eq!(bytes[25], 6, "alpha switches the file to RGBA");
        assert_eq!(decode_png(&bytes).unwrap().rgba, image.to_srgb8());
    }

    #[test]
    fn rejects_other_files() {
        assert!(decode_png(b"GIF89a").is_err());
        assert!(encode_png8(2, 2, 3, &[0; 5]).is_err());
    }
}
