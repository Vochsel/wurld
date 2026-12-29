//! Titles and captions: a small TrueType reader and an anti-aliased
//! rasteriser, with Liberation Sans built in (SIL Open Font License 1.1; see
//! `fonts/LICENSE-LiberationSans.txt`).

use crate::comp::blur;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;
use wurld_core::{Image, Vec2, Vec3};

static BUILTIN: &[u8] = include_bytes!("../fonts/LiberationSans-Regular.ttf");

/// A parsed TrueType font with quadratic outlines (`glyf`).
pub struct Font {
    data: Vec<u8>,
    glyf: usize,
    loca: usize,
    hmtx: usize,
    long_loca: bool,
    glyphs: usize,
    metrics: usize,
    units: f32,
    ascent: f32,
    descent: f32,
    line_gap: f32,
    /// Character to glyph, for every character the font maps.
    map: BTreeMap<u32, u16>,
}

fn u16_at(d: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(i)?, *d.get(i + 1)?]))
}

fn i16_at(d: &[u8], i: usize) -> Option<i16> {
    u16_at(d, i).map(|v| v as i16)
}

fn u32_at(d: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *d.get(i)?,
        *d.get(i + 1)?,
        *d.get(i + 2)?,
        *d.get(i + 3)?,
    ]))
}

/// A glyph outline as closed polygons in font units, curves already flattened.
type Outline = Vec<Vec<Vec2>>;

impl Font {
    /// The built-in font.
    pub fn builtin() -> &'static Font {
        static FONT: OnceLock<Font> = OnceLock::new();
        FONT.get_or_init(|| Font::parse(BUILTIN.to_vec()).expect("the built-in font is valid"))
    }

    /// Reads a `.ttf` file. OpenType fonts with PostScript outlines are not supported.
    pub fn parse(data: Vec<u8>) -> Result<Self, String> {
        let short = || "the font file is cut short".to_owned();
        let count = u16_at(&data, 4).ok_or_else(short)? as usize;
        let mut tables = BTreeMap::new();
        for i in 0..count {
            let record = 12 + i * 16;
            let tag = data.get(record..record + 4).ok_or_else(short)?.to_vec();
            tables.insert(tag, u32_at(&data, record + 8).ok_or_else(short)? as usize);
        }
        let table = |tag: &[u8; 4]| {
            tables
                .get(&tag[..])
                .copied()
                .ok_or_else(|| format!("the font has no `{}` table", String::from_utf8_lossy(tag)))
        };
        let (head, hhea, maxp, cmap) = (table(b"head")?, table(b"hhea")?, table(b"maxp")?, table(b"cmap")?);
        let mut font = Font {
            glyf: table(b"glyf")?,
            loca: table(b"loca")?,
            hmtx: table(b"hmtx")?,
            long_loca: i16_at(&data, head + 50).ok_or_else(short)? != 0,
            glyphs: u16_at(&data, maxp + 4).ok_or_else(short)? as usize,
            metrics: u16_at(&data, hhea + 34).ok_or_else(short)? as usize,
            units: u16_at(&data, head + 18).ok_or_else(short)? as f32,
            ascent: i16_at(&data, hhea + 4).ok_or_else(short)? as f32,
            descent: i16_at(&data, hhea + 6).ok_or_else(short)? as f32,
            line_gap: i16_at(&data, hhea + 8).ok_or_else(short)? as f32,
            map: BTreeMap::new(),
            data,
        };
        let d = &font.data;
        // Prefer a full Unicode table (format 12), then the basic plane (format 4).
        let subtables = u16_at(d, cmap + 2).ok_or_else(short)? as usize;
        let mut best: Option<(u16, usize)> = None;
        for i in 0..subtables {
            let record = cmap + 4 + i * 8;
            let (platform, encoding) = (
                u16_at(d, record).ok_or_else(short)?,
                u16_at(d, record + 2).ok_or_else(short)?,
            );
            let offset = cmap + u32_at(d, record + 4).ok_or_else(short)? as usize;
            let format = u16_at(d, offset).ok_or_else(short)?;
            let unicode = platform == 0 || (platform == 3 && (encoding == 1 || encoding == 10));
            if unicode && (format == 4 || format == 12) && best.is_none_or(|(f, _)| format > f) {
                best = Some((format, offset));
            }
        }
        let mut map = BTreeMap::new();
        match best {
            Some((12, t)) => {
                let groups = u32_at(d, t + 12).ok_or_else(short)? as usize;
                for g in 0..groups.min(1 << 16) {
                    let at = t + 16 + g * 12;
                    let (start, end, glyph) = (
                        u32_at(d, at).ok_or_else(short)?,
                        u32_at(d, at + 4).ok_or_else(short)?,
                        u32_at(d, at + 8).ok_or_else(short)?,
                    );
                    for c in start..=end.min(start + 0xffff) {
                        map.insert(c, (glyph + c - start) as u16);
                    }
                }
            }
            Some((_, t)) => {
                let segments = u16_at(d, t + 6).ok_or_else(short)? as usize / 2;
                let (ends, starts) = (t + 14, t + 16 + segments * 2);
                let (deltas, offsets) = (starts + segments * 2, starts + segments * 4);
                for s in 0..segments {
                    let (end, start) = (
                        u16_at(d, ends + s * 2).ok_or_else(short)?,
                        u16_at(d, starts + s * 2).ok_or_else(short)?,
                    );
                    let delta = u16_at(d, deltas + s * 2).ok_or_else(short)?;
                    let offset = u16_at(d, offsets + s * 2).ok_or_else(short)? as usize;
                    if start == 0xffff {
                        continue;
                    }
                    for c in start..=end {
                        let glyph = if offset == 0 {
                            c.wrapping_add(delta)
                        } else {
                            let at = offsets + s * 2 + offset + (c - start) as usize * 2;
                            match u16_at(d, at) {
                                Some(0) | None => 0,
                                Some(g) => g.wrapping_add(delta),
                            }
                        };
                        if glyph != 0 {
                            map.insert(c as u32, glyph);
                        }
                    }
                }
            }
            None => return Err("the font has no Unicode character map".into()),
        }
        font.map = map;
        Ok(font)
    }

    fn glyph(&self, c: char) -> u16 {
        self.map.get(&(c as u32)).copied().unwrap_or(0)
    }

    /// How far the pen moves after a glyph, in font units.
    fn advance(&self, glyph: u16) -> f32 {
        let index = (glyph as usize).min(self.metrics.saturating_sub(1));
        u16_at(&self.data, self.hmtx + index * 4).unwrap_or(0) as f32
    }

    fn glyph_range(&self, glyph: u16) -> Option<(usize, usize)> {
        let g = glyph as usize;
        if g >= self.glyphs {
            return None;
        }
        let at = |i: usize| -> Option<usize> {
            Some(if self.long_loca {
                u32_at(&self.data, self.loca + i * 4)? as usize
            } else {
                u16_at(&self.data, self.loca + i * 2)? as usize * 2
            })
        };
        let (start, end) = (at(g)?, at(g + 1)?);
        (end > start).then_some((self.glyf + start, self.glyf + end))
    }

    fn outline(&self, glyph: u16, depth: u32) -> Outline {
        self.read_outline(glyph, depth).unwrap_or_default()
    }

    fn read_outline(&self, glyph: u16, depth: u32) -> Option<Outline> {
        let d = &self.data;
        let (start, _) = self.glyph_range(glyph)?;
        let contours = i16_at(d, start)?;
        let mut out = Outline::new();
        if contours >= 0 {
            let contours = contours as usize;
            let mut ends = Vec::with_capacity(contours);
            for c in 0..contours {
                ends.push(u16_at(d, start + 10 + c * 2)? as usize);
            }
            let points = ends.last().map_or(0, |&e| e + 1);
            let instructions = u16_at(d, start + 10 + contours * 2)? as usize;
            let mut pos = start + 12 + contours * 2 + instructions;
            let mut flags = Vec::with_capacity(points);
            while flags.len() < points {
                let flag = *d.get(pos)?;
                pos += 1;
                flags.push(flag);
                if flag & 8 != 0 {
                    let repeat = *d.get(pos)?;
                    pos += 1;
                    for _ in 0..repeat {
                        flags.push(flag);
                    }
                }
            }
            flags.truncate(points);
            let read = |short: u8, same: u8, pos: &mut usize| -> Option<Vec<f32>> {
                let mut value = 0i32;
                let mut values = Vec::with_capacity(points);
                for &flag in &flags {
                    if flag & short != 0 {
                        let delta = *d.get(*pos)? as i32;
                        *pos += 1;
                        value += if flag & same != 0 { delta } else { -delta };
                    } else if flag & same == 0 {
                        value += i16_at(d, *pos)? as i32;
                        *pos += 2;
                    }
                    values.push(value as f32);
                }
                Some(values)
            };
            let xs = read(2, 16, &mut pos)?;
            let ys = read(4, 32, &mut pos)?;
            let mut first = 0;
            for &end in &ends {
                if end < first || end >= points {
                    break;
                }
                let n = end - first + 1;
                let point = |i: usize| Vec2::new(xs[first + i % n], ys[first + i % n]);
                let on = |i: usize| flags[first + i % n] & 1 != 0;
                // Start from a point on the curve, or the middle of two control points.
                let mut contour = Vec::new();
                let begin = (0..n).find(|&i| on(i));
                let (origin, offset) = match begin {
                    Some(i) => (point(i), i),
                    None => ((point(0) + point(1)) * 0.5, 0),
                };
                contour.push(origin);
                let mut current = origin;
                let mut i = 1;
                let steps = if begin.is_some() { n } else { n + 1 };
                while i <= steps {
                    let p = point(offset + i);
                    if on(offset + i) {
                        contour.push(p);
                        current = p;
                        i += 1;
                    } else {
                        let after = point(offset + i + 1);
                        let (end, consumed) = if on(offset + i + 1) {
                            (after, 2)
                        } else {
                            ((p + after) * 0.5, 1)
                        };
                        // A quadratic curve in a few straight pieces.
                        for s in 1..=6 {
                            let t = s as f32 / 6.0;
                            contour.push(current * ((1.0 - t) * (1.0 - t)) + p * (2.0 * t * (1.0 - t)) + end * (t * t));
                        }
                        current = end;
                        i += consumed;
                    }
                }
                out.push(contour);
                first = end + 1;
            }
        } else if depth < 4 {
            // A composite: other glyphs, moved and scaled.
            let mut pos = start + 10;
            loop {
                let flags = u16_at(d, pos)?;
                let component = u16_at(d, pos + 2)?;
                pos += 4;
                let (dx, dy) = if flags & 1 != 0 {
                    pos += 4;
                    (i16_at(d, pos - 4)? as f32, i16_at(d, pos - 2)? as f32)
                } else {
                    pos += 2;
                    (*d.get(pos - 2)? as i8 as f32, *d.get(pos - 1)? as i8 as f32)
                };
                let fixed = |at: usize| i16_at(d, at).map(|v| v as f32 / 16384.0);
                let mut m = [1.0, 0.0, 0.0, 1.0];
                if flags & 0x8 != 0 {
                    m[0] = fixed(pos)?;
                    m[3] = m[0];
                    pos += 2;
                } else if flags & 0x40 != 0 {
                    m[0] = fixed(pos)?;
                    m[3] = fixed(pos + 2)?;
                    pos += 4;
                } else if flags & 0x80 != 0 {
                    m = [fixed(pos)?, fixed(pos + 2)?, fixed(pos + 4)?, fixed(pos + 6)?];
                    pos += 8;
                }
                for contour in self.outline(component, depth + 1) {
                    out.push(
                        contour
                            .iter()
                            .map(|p| Vec2::new(m[0] * p.x + m[2] * p.y + dx, m[1] * p.x + m[3] * p.y + dy))
                            .collect(),
                    );
                }
                if flags & 0x20 == 0 {
                    break;
                }
            }
        }
        Some(out)
    }

    /// The width of a line of text at `size` pixels per em.
    pub fn width(&self, text: &str, size: f32) -> f32 {
        text.chars().map(|c| self.advance(self.glyph(c))).sum::<f32>() * size / self.units
    }

    /// Distance between baselines at `size` pixels per em.
    pub fn line_height(&self, size: f32) -> f32 {
        (self.ascent - self.descent + self.line_gap) * size / self.units
    }

    /// Height of the tallest letters above the baseline.
    pub fn ascent(&self, size: f32) -> f32 {
        self.ascent * size / self.units
    }

    /// Adds the coverage (0..1) of a line of text to `mask`, a `width * height`
    /// buffer, with the pen starting at `(x, baseline)` pixels (y down).
    #[allow(clippy::too_many_arguments)]
    pub fn rasterise(
        &self,
        mask: &mut [f32],
        width: usize,
        height: usize,
        text: &str,
        x: f32,
        baseline: f32,
        size: f32,
    ) {
        let scale = size / self.units;
        let mut pen = x;
        for c in text.chars() {
            let glyph = self.glyph(c);
            let outline = self.outline(glyph, 0);
            if !outline.is_empty() {
                let to_pixels = |p: Vec2| Vec2::new(pen + p.x * scale, baseline - p.y * scale);
                let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
                for p in outline.iter().flatten() {
                    let q = to_pixels(*p);
                    lo = lo.min(q);
                    hi = hi.max(q);
                }
                // Each glyph is filled in its own small buffer, then added to the mask.
                let (ox, oy) = (lo.x.floor() - 1.0, lo.y.floor() - 1.0);
                let (gw, gh) = ((hi.x - ox).ceil() as usize + 3, (hi.y - oy).ceil() as usize + 2);
                if gw * gh < 16_000_000 {
                    let mut cells = vec![0.0f32; gw * gh + 4];
                    for contour in &outline {
                        for i in 0..contour.len() {
                            let a = to_pixels(contour[i]) - Vec2::new(ox, oy);
                            let b = to_pixels(contour[(i + 1) % contour.len()]) - Vec2::new(ox, oy);
                            fill_line(&mut cells, gw, gh, a, b);
                        }
                    }
                    for gy in 0..gh {
                        let mut sum = 0.0;
                        let my = oy as i64 + gy as i64;
                        for gx in 0..gw {
                            sum += cells[gy * gw + gx];
                            let mx = ox as i64 + gx as i64;
                            if sum.abs() > 1e-4 && mx >= 0 && my >= 0 && (mx as usize) < width && (my as usize) < height
                            {
                                let cell = &mut mask[my as usize * width + mx as usize];
                                *cell = (*cell + sum.abs().min(1.0)).min(1.0);
                            }
                        }
                    }
                }
            }
            pen += self.advance(glyph) * scale;
        }
    }
}

/// Adds the signed area a line covers to each cell it crosses (after Raph
/// Levien's font-rs). A running sum along each row then gives coverage.
fn fill_line(cells: &mut [f32], width: usize, height: usize, p0: Vec2, p1: Vec2) {
    if (p0.y - p1.y).abs() < 1e-9 {
        return;
    }
    let (dir, p0, p1) = if p0.y < p1.y { (1.0, p0, p1) } else { (-1.0, p1, p0) };
    let dxdy = (p1.x - p0.x) / (p1.y - p0.y);
    let mut x = p0.x;
    if p0.y < 0.0 {
        x -= p0.y * dxdy;
    }
    for y in (p0.y.max(0.0) as usize)..(p1.y.ceil().max(0.0) as usize).min(height) {
        let row = y * width;
        let dy = ((y + 1) as f32).min(p1.y) - (y as f32).max(p0.y);
        let x_next = x + dxdy * dy;
        let d = dy * dir;
        let (x0, x1) = if x < x_next { (x, x_next) } else { (x_next, x) };
        let x0_floor = x0.floor();
        let x0i = (x0_floor as i64).clamp(0, width as i64 - 1) as usize;
        let x1_ceil = x1.ceil();
        let x1i = (x1_ceil as i64).clamp(0, width as i64) as usize;
        if x1i <= x0i + 1 {
            let xmf = 0.5 * (x + x_next) - x0_floor;
            cells[row + x0i] += d - d * xmf;
            cells[row + x0i + 1] += d * xmf;
        } else {
            let s = 1.0 / (x1 - x0);
            let x0f = x0 - x0_floor;
            let a0 = 0.5 * s * (1.0 - x0f) * (1.0 - x0f);
            let x1f = x1 - x1_ceil + 1.0;
            let am = 0.5 * s * x1f * x1f;
            cells[row + x0i] += d * a0;
            if x1i == x0i + 2 {
                cells[row + x0i + 1] += d * (1.0 - a0 - am);
            } else {
                let a1 = s * (1.5 - x0f);
                cells[row + x0i + 1] += d * (a1 - a0);
                for cell in &mut cells[row + x0i + 2..row + x1i - 1] {
                    *cell += d * s;
                }
                let a2 = a1 + (x1i - x0i - 3) as f32 * s;
                cells[row + x1i - 1] += d * (1.0 - a2 - am);
            }
            cells[row + x1i] += d * am;
        }
        x = x_next;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left,
    #[default]
    Centre,
    Right,
}

/// Text laid over a picture. Positions and sizes are fractions of the frame,
/// so a title looks the same at every resolution.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Title {
    /// The words. `\n` starts a new line; long lines wrap at `max_width`.
    pub text: String,
    /// Letter size (the em) as a fraction of the frame height.
    pub size: f32,
    /// Where the text is anchored across the frame, 0 (left) to 1 (right).
    pub x: f32,
    /// Where the block's middle sits down the frame, 0 (top) to 1 (bottom).
    pub y: f32,
    pub align: Align,
    /// Display-linear colour.
    pub color: Vec3,
    pub opacity: f32,
    /// Strength of the soft dark halo that keeps text readable on bright pictures, 0 to 1.
    pub shadow: f32,
    /// Widest a line may be, as a fraction of the frame width.
    pub max_width: f32,
}

impl Default for Title {
    fn default() -> Self {
        Self {
            text: String::new(),
            size: 0.08,
            x: 0.5,
            y: 0.5,
            align: Align::Centre,
            color: Vec3::ONE,
            opacity: 1.0,
            shadow: 0.0,
            max_width: 0.84,
        }
    }
}

impl Title {
    /// A caption: small, low in the frame, with a halo.
    pub fn caption(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            size: 0.042,
            y: 0.88,
            shadow: 0.75,
            color: Vec3::splat(0.92),
            ..Default::default()
        }
    }

    /// The text broken into lines that fit `max_width` in a frame.
    pub fn lines(&self, font: &Font, frame_width: u32, frame_height: u32) -> Vec<String> {
        let size = self.size * frame_height as f32;
        let limit = self.max_width * frame_width as f32;
        let mut lines = Vec::new();
        for paragraph in self.text.split('\n') {
            let mut line = String::new();
            for word in paragraph.split_whitespace() {
                let candidate = if line.is_empty() {
                    word.to_owned()
                } else {
                    format!("{line} {word}")
                };
                if !line.is_empty() && font.width(&candidate, size) > limit {
                    lines.push(std::mem::take(&mut line));
                    line = word.to_owned();
                } else {
                    line = candidate;
                }
            }
            lines.push(line);
        }
        lines
    }

    /// Draws the title on a display-linear image. `opacity` multiplies the title's own (for fades).
    pub fn draw(&self, image: &mut Image, font: &Font, opacity: f32) {
        let (w, h) = (image.width as usize, image.height as usize);
        let opacity = (self.opacity * opacity).clamp(0.0, 1.0);
        if opacity <= 0.0 || self.text.trim().is_empty() || w == 0 || h == 0 {
            return;
        }
        let size = self.size * h as f32;
        let lines = self.lines(font, image.width, image.height);
        let line_height = font.line_height(size);
        let top = self.y * h as f32 - line_height * lines.len() as f32 * 0.5;
        // Only the rows the text and its halo touch need a mask.
        let margin = (size * 0.6).ceil() as i64 + 2;
        let first = ((top.floor() as i64 - margin).max(0) as usize).min(h);
        let last = (((top + line_height * lines.len() as f32).ceil() as i64 + margin).max(0) as usize).min(h);
        if last <= first {
            return;
        }
        let rows = last - first;
        let mut mask = vec![0.0f32; w * rows];
        for (i, line) in lines.iter().enumerate() {
            let width = font.width(line, size);
            let x = self.x * w as f32
                - match self.align {
                    Align::Left => 0.0,
                    Align::Centre => width * 0.5,
                    Align::Right => width,
                };
            let baseline = top + line_height * i as f32 + font.ascent(size) + (line_height - size * 1.15) * 0.5;
            font.rasterise(&mut mask, w, rows, line, x, baseline - first as f32, size);
        }
        if self.shadow > 0.0 {
            let mut halo: Vec<Vec3> = mask.iter().map(|&m| Vec3::splat(m)).collect();
            blur(&mut halo, w, rows, (size * 0.09).max(1.0));
            for (i, value) in halo.iter().enumerate() {
                // The blur thins the mask; lift it back so the halo hugs the letters.
                let a = (value.x * 2.2).min(1.0) * self.shadow * opacity;
                let p = &mut image.pixels[first * w + i];
                for channel in p.iter_mut().take(3) {
                    *channel *= 1.0 - a;
                }
            }
        }
        for (i, &m) in mask.iter().enumerate() {
            if m > 0.0 {
                let a = m * opacity;
                let p = &mut image.pixels[first * w + i];
                for k in 0..3 {
                    p[k] += (self.color[k] - p[k]) * a;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(text: &str, size: f32) -> (Vec<f32>, usize, usize) {
        let (w, h) = (256usize, 96usize);
        let mut mask = vec![0.0f32; w * h];
        Font::builtin().rasterise(&mut mask, w, h, text, 10.0, 70.0, size);
        (mask, w, h)
    }

    #[test]
    fn built_in_font_measures_and_fills_letters() {
        let font = Font::builtin();
        assert!(font.map.len() > 500);
        let (wide, narrow) = (font.width("M", 100.0), font.width("i", 100.0));
        assert!(
            wide > 70.0 && wide < 95.0 && narrow > 15.0 && narrow < 30.0,
            "{wide} {narrow}"
        );
        assert!((font.width("Mi", 100.0) - wide - narrow).abs() < 1e-3);
        assert!(font.line_height(100.0) > 100.0 && font.line_height(100.0) < 130.0);

        // A capital I at 64 px is a solid bar: about 0.72 em tall and 0.09 em wide.
        let (m, w, h) = mask("I", 64.0);
        let area: f32 = m.iter().sum();
        assert!((area - 0.72 * 64.0 * 0.09 * 64.0).abs() < 60.0, "{area}");
        assert!(m.iter().all(|&v| (0.0..=1.0).contains(&v)));
        let rows_inked = (0..h)
            .filter(|&y| m[y * w..(y + 1) * w].iter().any(|&v| v > 0.5))
            .count();
        assert!((rows_inked as f32 - 0.72 * 64.0).abs() < 3.0, "{rows_inked}");
        // Nothing below the baseline for an I, and nothing far to the right.
        assert!(m[72 * w..].iter().all(|&v| v == 0.0));
        // An O has a hole: its centre is empty and its ring is full.
        let (m, w, _) = mask("O", 64.0);
        let centre_x = 10 + (font.width("O", 64.0) * 0.5) as usize;
        assert!(m[47 * w + centre_x] < 0.05, "the middle of O is open");
        assert!(m[47 * w + 10..47 * w + centre_x].iter().any(|&v| v > 0.95));
        // Accented letters are composites; they have ink above the base letter.
        let (plain, _, _) = mask("e", 64.0);
        let (accent, w, _) = mask("é", 64.0);
        let ink_above = |m: &[f32]| m[..30 * w].iter().sum::<f32>();
        assert!(ink_above(&accent) > ink_above(&plain) + 20.0);
    }

    #[test]
    fn titles_wrap_align_and_fade() {
        let font = Font::builtin();
        let title = Title {
            text: "one two three four five six".into(),
            size: 0.1,
            max_width: 0.5,
            ..Default::default()
        };
        let lines = title.lines(font, 400, 200);
        assert!(lines.len() >= 2, "{lines:?}");
        assert!(lines.iter().all(|l| font.width(l, 20.0) <= 200.0));
        assert_eq!(
            Title {
                text: "a\nb".into(),
                ..Default::default()
            }
            .lines(font, 400, 200),
            ["a", "b"]
        );

        let mut image = Image::new(320, 180);
        Title {
            text: "WURLD".into(),
            size: 0.3,
            ..Default::default()
        }
        .draw(&mut image, font, 1.0);
        let lit: Vec<u32> = (0..320)
            .filter(|&x| (0..180).any(|y| image.get(x, y)[0] > 0.5))
            .collect();
        let (left, right) = (*lit.first().unwrap() as i32, *lit.last().unwrap() as i32);
        assert!((left + right - 320).abs() < 12, "centred: {left}..{right}");
        assert!(image.get(2, 2)[0] == 0.0);

        let mut bright = Image {
            width: 320,
            height: 180,
            pixels: vec![[1.0; 4]; 320 * 180],
        };
        let caption = Title::caption("A quiet morning");
        caption.draw(&mut bright, font, 1.0);
        let darkest = bright.pixels.iter().map(|p| p[0]).fold(1.0f32, f32::min);
        assert!(darkest < 0.6, "the halo darkens a bright picture: {darkest}");
        let mut faded = Image {
            width: 320,
            height: 180,
            pixels: vec![[1.0; 4]; 320 * 180],
        };
        caption.draw(&mut faded, font, 0.0);
        assert!(faded.pixels.iter().all(|p| p[0] == 1.0));
        let json = serde_json::to_string(&caption).unwrap();
        assert_eq!(serde_json::from_str::<Title>(&json).unwrap(), caption);
    }

    #[test]
    fn bad_fonts_are_errors() {
        assert!(Font::parse(vec![0; 8]).is_err());
        assert!(Font::parse(b"OTTO not a font at all".to_vec()).is_err());
    }
}
