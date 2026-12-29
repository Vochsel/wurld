//! zlib/DEFLATE written for this crate, so images need no external codec.
//! The compressor uses LZ77 with hash chains and fixed Huffman codes; the
//! decompressor reads every block type.

use crate::IoError;

fn error(message: &str) -> IoError {
    IoError::Format {
        format: "deflate",
        message: message.to_owned(),
    }
}

pub fn crc32(bytes: &[u8]) -> u32 {
    crc32_update(0, bytes)
}

/// Continues a CRC-32 over more bytes.
pub fn crc32_update(crc: u32, bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut n = 0;
        while n < 256 {
            let mut c = n as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
                k += 1;
            }
            table[n] = c;
            n += 1;
        }
        table
    };
    let mut c = !crc;
    for &b in bytes {
        c = TABLE[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    !c
}

pub fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in bytes.chunks(5552) {
        for &byte in chunk {
            a += byte as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

struct BitWriter {
    out: Vec<u8>,
    bits: u64,
    count: u32,
}

impl BitWriter {
    fn put(&mut self, value: u32, bits: u32) {
        self.bits |= (value as u64) << self.count;
        self.count += bits;
        while self.count >= 8 {
            self.out.push(self.bits as u8);
            self.bits >>= 8;
            self.count -= 8;
        }
    }

    /// Huffman codes are sent most significant bit first.
    fn put_code(&mut self, code: u32, bits: u32) {
        self.put(code.reverse_bits() >> (32 - bits), bits);
    }

    fn literal(&mut self, symbol: u32) {
        match symbol {
            0..=143 => self.put_code(0x30 + symbol, 8),
            144..=255 => self.put_code(0x190 + symbol - 144, 9),
            256..=279 => self.put_code(symbol - 256, 7),
            _ => self.put_code(0xc0 + symbol - 280, 8),
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            self.out.push(self.bits as u8);
        }
        self.out
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145,
    8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];

/// Raw DEFLATE stream of `data`.
pub fn deflate(data: &[u8]) -> Vec<u8> {
    const WINDOW: usize = 32768;
    const HASH_BITS: u32 = 15;
    const CHAIN: usize = 24;
    let mut w = BitWriter {
        out: Vec::with_capacity(data.len() / 2 + 16),
        bits: 0,
        count: 0,
    };
    w.put(1, 1);
    w.put(1, 2);
    let mut head = vec![u32::MAX; 1 << HASH_BITS];
    let mut prev = vec![u32::MAX; data.len()];
    let hash = |i: usize| -> usize {
        let v = u32::from_le_bytes([data[i], data[i + 1], data[i + 2], 0]);
        (v.wrapping_mul(0x9e37_79b1) >> (32 - HASH_BITS)) as usize
    };
    let mut i = 0;
    while i < data.len() {
        let (mut best_len, mut best_dist) = (0usize, 0usize);
        if i + 3 <= data.len() {
            let h = hash(i);
            let mut candidate = head[h];
            let limit = (data.len() - i).min(258);
            let mut steps = 0;
            while candidate != u32::MAX && steps < CHAIN {
                let c = candidate as usize;
                if i - c > WINDOW {
                    break;
                }
                if data[c + best_len.min(limit - 1)] == data[i + best_len.min(limit - 1)] {
                    let mut len = 0;
                    while len < limit && data[c + len] == data[i + len] {
                        len += 1;
                    }
                    if len > best_len {
                        best_len = len;
                        best_dist = i - c;
                        if len == limit {
                            break;
                        }
                    }
                }
                candidate = prev[c];
                steps += 1;
            }
            prev[i] = head[h];
            head[h] = i as u32;
        }
        if best_len >= 3 {
            let code = LENGTH_BASE.partition_point(|&b| b as usize <= best_len) - 1;
            w.literal(257 + code as u32);
            w.put(
                (best_len - LENGTH_BASE[code] as usize) as u32,
                LENGTH_EXTRA[code] as u32,
            );
            let code = DIST_BASE.partition_point(|&b| b as usize <= best_dist) - 1;
            w.put_code(code as u32, 5);
            w.put((best_dist - DIST_BASE[code] as usize) as u32, DIST_EXTRA[code] as u32);
            for (k, link) in prev.iter_mut().enumerate().take(i + best_len).skip(i + 1) {
                if k + 3 <= data.len() {
                    let h = hash(k);
                    *link = head[h];
                    head[h] = k as u32;
                }
            }
            i += best_len;
        } else {
            w.literal(data[i] as u32);
            i += 1;
        }
    }
    w.literal(256);
    w.finish()
}

/// `data` in a zlib wrapper.
pub fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x9c];
    out.extend(deflate(data));
    out.extend(adler32(data).to_be_bytes());
    out
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bits: u64,
    count: u32,
}

impl BitReader<'_> {
    fn fill(&mut self) {
        while self.count <= 56 && self.pos < self.data.len() {
            self.bits |= (self.data[self.pos] as u64) << self.count;
            self.pos += 1;
            self.count += 8;
        }
    }

    fn take(&mut self, n: u32) -> Result<u32, IoError> {
        if n == 0 {
            return Ok(0);
        }
        self.fill();
        if self.count < n {
            return Err(error("the stream ends early"));
        }
        let v = (self.bits & ((1u64 << n) - 1)) as u32;
        self.bits >>= n;
        self.count -= n;
        Ok(v)
    }
}

/// A canonical Huffman decoder: counts per length and symbols in code order.
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Self {
        let mut counts = [0u16; 16];
        for &l in lengths {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let mut offsets = [0u16; 16];
        for i in 1..16 {
            offsets[i] = offsets[i - 1] + counts[i - 1];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (symbol, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbols[offsets[l as usize] as usize] = symbol as u16;
                offsets[l as usize] += 1;
            }
        }
        Self { counts, symbols }
    }

    fn decode(&self, r: &mut BitReader) -> Result<u32, IoError> {
        r.fill();
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        let mut bits = r.bits;
        for len in 1..16 {
            if r.count < len as u32 {
                break;
            }
            code |= (bits & 1) as i32;
            bits >>= 1;
            let count = self.counts[len] as i32;
            if code - count < first {
                r.bits >>= len;
                r.count -= len as u32;
                return Ok(self.symbols[(index + code - first) as usize] as u32);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(error("bad Huffman code"))
    }
}

/// Decodes a raw DEFLATE stream. Returns the bytes and how much input was read.
pub fn inflate(data: &[u8]) -> Result<(Vec<u8>, usize), IoError> {
    let mut r = BitReader {
        data,
        pos: 0,
        bits: 0,
        count: 0,
    };
    let mut out = Vec::with_capacity(data.len() * 3);
    loop {
        let last = r.take(1)?;
        match r.take(2)? {
            0 => {
                let drop = r.count % 8;
                r.take(drop)?;
                let len = r.take(16)? as usize;
                let _nlen = r.take(16)?;
                for _ in 0..len {
                    out.push(r.take(8)? as u8);
                }
            }
            kind @ (1 | 2) => {
                let (lit, dist) = if kind == 1 {
                    let mut lengths = [8u8; 288];
                    lengths[144..256].fill(9);
                    lengths[256..280].fill(7);
                    (Huffman::new(&lengths), Huffman::new(&[5u8; 30]))
                } else {
                    let hlit = r.take(5)? as usize + 257;
                    let hdist = r.take(5)? as usize + 1;
                    let hclen = r.take(4)? as usize + 4;
                    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                    let mut code_lengths = [0u8; 19];
                    for &slot in ORDER.iter().take(hclen) {
                        code_lengths[slot] = r.take(3)? as u8;
                    }
                    let codes = Huffman::new(&code_lengths);
                    let mut lengths = vec![0u8; hlit + hdist];
                    let mut i = 0;
                    while i < lengths.len() {
                        let symbol = codes.decode(&mut r)?;
                        let (value, repeat) = match symbol {
                            0..=15 => (symbol as u8, 1),
                            16 => {
                                if i == 0 {
                                    return Err(error("repeat with nothing before it"));
                                }
                                (lengths[i - 1], 3 + r.take(2)? as usize)
                            }
                            17 => (0, 3 + r.take(3)? as usize),
                            _ => (0, 11 + r.take(7)? as usize),
                        };
                        if i + repeat > lengths.len() {
                            return Err(error("too many code lengths"));
                        }
                        lengths[i..i + repeat].fill(value);
                        i += repeat;
                    }
                    (Huffman::new(&lengths[..hlit]), Huffman::new(&lengths[hlit..]))
                };
                loop {
                    let symbol = lit.decode(&mut r)?;
                    match symbol {
                        0..=255 => out.push(symbol as u8),
                        256 => break,
                        _ => {
                            let code = symbol as usize - 257;
                            if code >= 29 {
                                return Err(error("bad length code"));
                            }
                            let len = LENGTH_BASE[code] as usize + r.take(LENGTH_EXTRA[code] as u32)? as usize;
                            let code = dist.decode(&mut r)? as usize;
                            if code >= 30 {
                                return Err(error("bad distance code"));
                            }
                            let distance = DIST_BASE[code] as usize + r.take(DIST_EXTRA[code] as u32)? as usize;
                            if distance > out.len() {
                                return Err(error("distance reaches before the start"));
                            }
                            let start = out.len() - distance;
                            for k in 0..len {
                                out.push(out[start + k]);
                            }
                        }
                    }
                }
            }
            _ => return Err(error("bad block type")),
        }
        if last == 1 {
            break;
        }
    }
    let unread = (r.count / 8) as usize;
    Ok((out, r.pos - unread))
}

pub fn zlib_decompress(data: &[u8]) -> Result<Vec<u8>, IoError> {
    if data.len() < 6 || data[0] & 0x0f != 8 {
        return Err(error("not a zlib stream"));
    }
    let (out, used) = inflate(&data[2..])?;
    let tail = data
        .get(2 + used..2 + used + 4)
        .ok_or_else(|| error("missing checksum"))?;
    if u32::from_be_bytes([tail[0], tail[1], tail[2], tail[3]]) != adler32(&out) {
        return Err(error("checksum mismatch"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_match_known_values() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn reads_dynamic_huffman_blocks_from_zlib() {
        // 3000 bytes of a repeating pattern, compressed by zlib at level 9 into one dynamic block.
        let hex = "78daedce890103210800b0595144fc0ef1c1f53b48c90401a675e55920a8152884b8e0968660ede329c93446b59576d32fe041\
c10c856fa87b5769d7b0e675c659e769806f8dde23e32739be3668b437ebd2dc48d28693f9d14432c2b963ab0f8db9eb78306d1f133ba513c6\
7904402a4d2dd29fb08c902cef32589587951a38cd05fef6b7bffded6f7ffbdbdffef6f71fbd7fde6cf00f";
        let packed: Vec<u8> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
            .collect();
        // The block type is in bits 1 and 2 of the first byte after the header: 2 is dynamic.
        assert_eq!((packed[2] >> 1) & 3, 2);
        let expected: Vec<u8> = (0..3000u32)
            .map(|i| ((i * i * 7 + (i >> 3) * 13) % 23 + 97) as u8)
            .collect();
        assert_eq!(zlib_decompress(&packed).unwrap(), expected);
    }

    #[test]
    fn round_trips_text_noise_and_runs() {
        let mut rng = wurld_core::Rng::new(5);
        let noise: Vec<u8> = (0..70_000).map(|_| rng.next_u32() as u8).collect();
        let text = b"the quick brown fox jumps over the lazy dog. ".repeat(900);
        let runs = vec![7u8; 100_000];
        for data in [&noise[..], &text[..], &runs[..], b"", b"a"] {
            let packed = zlib_compress(data);
            assert_eq!(zlib_decompress(&packed).unwrap(), data);
        }
        assert!(zlib_compress(&text).len() < text.len() / 20);
        assert!(zlib_compress(&runs).len() < 1000);
    }

    #[test]
    fn reads_stored_and_dynamic_blocks() {
        // "hello hello hello hello\n" from zlib at level 0 and level 9 (raw streams).
        let stored = [
            0x01, 0x18, 0x00, 0xe7, 0xff, b'h', b'e', b'l', b'l', b'o', b' ', b'h', b'e', b'l', b'l', b'o', b' ', b'h',
            b'e', b'l', b'l', b'o', b' ', b'h', b'e', b'l', b'l', b'o', b'\n',
        ];
        assert_eq!(inflate(&stored).unwrap().0, b"hello hello hello hello\n");
        // A dynamic block made by zlib level 9: "abcdefgh" 30 times, 40 'z', then 0..64 twice.
        let dynamic = [
            0x4b, 0x4c, 0x4a, 0x4e, 0x49, 0x4d, 0x4b, 0xcf, 0x48, 0x1c, 0x21, 0x74, 0x15, 0x91, 0x80, 0x81, 0x91, 0x89,
            0x99, 0x85, 0x95, 0x8d, 0x9d, 0x83, 0x93, 0x8b, 0x9b, 0x87, 0x97, 0x8f, 0x5f, 0x40, 0x50, 0x48, 0x58, 0x44,
            0x54, 0x4c, 0x5c, 0x42, 0x52, 0x4a, 0x5a, 0x46, 0x56, 0x4e, 0x5e, 0x41, 0x51, 0x49, 0x59, 0x45, 0x55, 0x4d,
            0x5d, 0x43, 0x53, 0x4b, 0x5b, 0x47, 0x57, 0x4f, 0xdf, 0xc0, 0xd0, 0xc8, 0xd8, 0xc4, 0xd4, 0xcc, 0xdc, 0xc2,
            0xd2, 0xca, 0xda, 0xc6, 0xd6, 0xce, 0x9e, 0x52, 0xfd, 0x00,
        ];
        let mut expect = b"abcdefgh".repeat(30);
        expect.extend([b'z'; 40]);
        expect.extend((0..64).chain(0..64));
        assert_eq!(inflate(&dynamic).unwrap().0, expect);
    }
}
