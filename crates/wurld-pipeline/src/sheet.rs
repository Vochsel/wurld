//! Sheets: many pictures on one page with words under them. Storyboards,
//! contact sheets and review sheets are all this.

use wurld_core::{Image, Vec3};
use wurld_render::comp;
use wurld_render::text::{Align, Font, Title};

/// One picture on a sheet.
pub struct Tile {
    pub image: Image,
    /// The line under the picture, such as a shot id.
    pub label: String,
    /// A second, dimmer line: what the camera does, a timecode, a finding.
    pub detail: String,
    /// A coloured frame round the picture, to mark a problem.
    pub mark: Option<Vec3>,
}

impl Tile {
    pub fn new(image: Image, label: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            image,
            label: label.into(),
            detail: detail.into(),
            mark: None,
        }
    }
}

fn text(sheet: &mut Image, words: &str, x: f32, y: f32, size: f32, width: f32, shade: f32) {
    let (w, h) = (sheet.width as f32, sheet.height as f32);
    Title {
        text: words.to_owned(),
        size: size / h,
        x: x / w,
        y: y / h,
        align: Align::Left,
        color: Vec3::splat(shade),
        max_width: width / w,
        ..Default::default()
    }
    .draw(sheet, Font::builtin(), 1.0);
}

/// Cuts words to what fits a width at a size, with an ellipsis.
fn fit(words: &str, size: f32, width: f32) -> String {
    let font = Font::builtin();
    if font.width(words, size) <= width {
        return words.to_owned();
    }
    let mut out = String::new();
    for c in words.chars() {
        if font.width(&format!("{out}{c}..."), size) > width {
            break;
        }
        out.push(c);
    }
    out + "..."
}

/// Lays tiles out in rows of `columns`, each picture `tile_width` wide and
/// as tall as the first tile's shape asks, under a heading.
pub fn sheet(heading: &str, tiles: &[Tile], columns: u32, tile_width: u32) -> Image {
    let columns = columns.max(1);
    let tile_width = tile_width.max(48);
    let tile_height = tiles
        .first()
        .map(|t| ((tile_width as f32 * t.image.height as f32 / t.image.width.max(1) as f32).round() as u32).max(8))
        .unwrap_or(tile_width);
    let gap = (tile_width / 20).max(6);
    let line = (tile_width / 13).clamp(12, 22);
    let lines = if tiles.iter().any(|t| !t.detail.is_empty()) {
        2
    } else {
        1
    };
    let head = if heading.is_empty() { 0 } else { line * 2 + gap };
    let rows = (tiles.len() as u32).div_ceil(columns).max(1);
    let (cell_w, cell_h) = (tile_width + gap, tile_height + line * lines + gap + 4);
    let mut sheet = Image::new(columns * cell_w + gap, head + rows * cell_h + gap);
    sheet.pixels.fill([0.012, 0.012, 0.014, 1.0]);
    if !heading.is_empty() {
        let width = sheet.width as f32 - 2.0 * gap as f32;
        let size = line as f32 * 1.05;
        text(
            &mut sheet,
            &fit(heading, size, width),
            gap as f32,
            gap as f32 + line as f32,
            size,
            width,
            0.9,
        );
    }
    for (i, tile) in tiles.iter().enumerate() {
        let (column, row) = (i as u32 % columns, i as u32 / columns);
        let (x, y) = (gap + column * cell_w, head + gap + row * cell_h);
        if let Some(colour) = tile.mark {
            let border = Image {
                width: tile_width + 4,
                height: tile_height + 4,
                pixels: vec![[colour.x, colour.y, colour.z, 1.0]; ((tile_width + 4) * (tile_height + 4)) as usize],
            };
            comp::paste(&mut sheet, &border, x.saturating_sub(2), y.saturating_sub(2));
        }
        let small = if (tile.image.width, tile.image.height) == (tile_width, tile_height) {
            tile.image.clone()
        } else {
            comp::resize(&tile.image, tile_width, tile_height)
        };
        comp::paste(&mut sheet, &small, x, y);
        let size = line as f32 * 0.72;
        let below = (y + tile_height) as f32 + 3.0;
        let width = tile_width as f32;
        text(
            &mut sheet,
            &fit(&tile.label, size, width),
            x as f32,
            below + line as f32 * 0.5,
            size,
            width,
            0.85,
        );
        if !tile.detail.is_empty() {
            let dim = fit(&tile.detail, size * 0.92, width);
            text(
                &mut sheet,
                &dim,
                x as f32,
                below + line as f32 * 1.5,
                size * 0.92,
                width,
                0.5,
            );
        }
    }
    sheet
}

/// A plain card: words on black, for the start and end of a film.
pub fn card(width: u32, height: u32, title: &str, subtitle: &str) -> Image {
    let mut image = Image::new(width, height);
    image.pixels.fill([0.0, 0.0, 0.0, 1.0]);
    let font = Font::builtin();
    Title {
        text: title.to_owned(),
        size: 0.1,
        y: if subtitle.is_empty() { 0.5 } else { 0.45 },
        ..Default::default()
    }
    .draw(&mut image, font, 1.0);
    if !subtitle.is_empty() {
        Title {
            text: subtitle.to_owned(),
            size: 0.045,
            y: 0.62,
            color: Vec3::splat(0.6),
            ..Default::default()
        }
        .draw(&mut image, font, 1.0);
    }
    image
}

/// `12.5` seconds as `00:12.50`.
pub fn timecode(seconds: f64) -> String {
    let seconds = seconds.max(0.0);
    format!("{:02}:{:05.2}", (seconds / 60.0) as u64, seconds % 60.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheets_lay_out_tiles_with_labels_and_marks() {
        let green = Image {
            width: 32,
            height: 18,
            pixels: vec![[0.0, 1.0, 0.0, 1.0]; 32 * 18],
        };
        let mut tiles: Vec<Tile> = (0..5)
            .map(|i| Tile::new(green.clone(), format!("shot-{i}"), "wide, 4.0 s"))
            .collect();
        tiles[1].mark = Some(Vec3::new(1.0, 0.0, 0.0));
        let page = sheet("A film", &tiles, 3, 160);
        // 16:9 tiles keep their shape: 160 wide is 90 high.
        assert_eq!(page.width, 3 * 168 + 8);
        let lit = |x0: u32, y0: u32, x1: u32, y1: u32, channel: usize| {
            (x0..x1).any(|x| (y0..y1).any(|y| page.get(x, y)[channel] > 0.5))
        };
        assert!(lit(8, 0, 200, 30, 0), "the heading is drawn");
        let top = 12 * 2 + 8 + 8;
        assert_eq!(page.get(20, top + 20)[1], 1.0, "the first picture");
        assert_eq!(
            page.get(8 + 168 - 2, top + 20)[0],
            1.0,
            "the red frame round the second"
        );
        assert!(lit(8, top + 92, 168, top + 120, 1), "the label under the first");
        assert_eq!(timecode(72.5), "01:12.50");
        let title = card(160, 90, "Title", "a film");
        assert!(title.pixels.iter().any(|p| p[0] > 0.5));
    }
}
