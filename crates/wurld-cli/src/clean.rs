//! Takes the noise out of a frame: with the built-in filter, or with Intel's
//! Open Image Denoise when the environment variable `WURLD_OIDN` names its
//! `oidnDenoise` program. OIDN is a separate download (Apache-2.0) and holds
//! hair and fur far better; everything works without it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use wurld_core::Image;
use wurld_render::{DenoiseSettings, Frame};

/// The `oidnDenoise` program to use, if one is named.
pub fn oidn() -> Option<PathBuf> {
    std::env::var_os("WURLD_OIDN")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
}

/// Denoises `frame.beauty` in place.
pub fn denoise(frame: &mut Frame) -> Result<(), String> {
    match oidn() {
        None => {
            wurld_render::denoise(frame, &DenoiseSettings::default());
            Ok(())
        }
        Some(program) => {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let name = format!(
                "wurld-oidn-{}-{}",
                std::process::id(),
                COUNT.fetch_add(1, Ordering::Relaxed)
            );
            let folder = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            let cleaned = with_oidn(&program, frame, &folder);
            let _ = std::fs::remove_dir_all(&folder);
            frame.beauty = cleaned?;
            Ok(())
        }
    }
}

fn with_oidn(program: &Path, frame: &Frame, folder: &Path) -> Result<Image, String> {
    let file = |name: &str| folder.join(name);
    for (name, image) in [
        ("color.pfm", &frame.beauty),
        ("albedo.pfm", &frame.albedo),
        ("normal.pfm", &frame.normal),
    ] {
        std::fs::write(file(name), to_pfm(image)).map_err(|e| format!("{}: {e}", file(name).display()))?;
    }
    let output = Command::new(program)
        .arg("--hdr")
        .arg(file("color.pfm"))
        .arg("--alb")
        .arg(file("albedo.pfm"))
        .arg("--nrm")
        .arg(file("normal.pfm"))
        .arg("-o")
        .arg(file("clean.pfm"))
        .output()
        .map_err(|e| format!("WURLD_OIDN: cannot run {}: {e}", program.display()))?;
    if !output.status.success() {
        return Err(format!(
            "{} failed: {}",
            program.display(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let bytes = std::fs::read(file("clean.pfm")).map_err(|e| format!("{}: {e}", program.display()))?;
    from_pfm(&bytes, frame.width, frame.height)
}

/// Portable float map: three little-endian floats a pixel, from the bottom row up.
fn to_pfm(image: &Image) -> Vec<u8> {
    let mut out = format!("PF\n{} {}\n-1.0\n", image.width, image.height).into_bytes();
    for row in image.pixels.chunks_exact(image.width as usize).rev() {
        for value in row.iter().flat_map(|p| &p[..3]) {
            out.extend(value.to_le_bytes());
        }
    }
    out
}

fn from_pfm(bytes: &[u8], width: u32, height: u32) -> Result<Image, String> {
    let row = width as usize * 12;
    let start = bytes
        .len()
        .checked_sub(row * height as usize)
        .ok_or("OIDN wrote a picture of the wrong size")?;
    let mut image = Image::new(width, height);
    let rows = bytes[start..].chunks_exact(row).rev();
    for (line, target) in rows.zip(image.pixels.chunks_exact_mut(width as usize)) {
        for (c, p) in line.as_chunks::<12>().0.iter().zip(target) {
            let value = |i: usize| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
            *p = [value(0), value(4), value(8), 1.0];
        }
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_maps_survive_a_round_trip() {
        let mut image = Image::new(3, 2);
        for (i, p) in image.pixels.iter_mut().enumerate() {
            *p = [i as f32, 0.5, -1.0, 1.0];
        }
        assert_eq!(from_pfm(&to_pfm(&image), 3, 2).unwrap(), image);
        assert!(from_pfm(b"short", 3, 2).is_err());
    }
}
