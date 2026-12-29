//! Files that are not JSON: pictures, sound, and what ffmpeg makes of them.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use wurld_core::Image;

pub fn read_png(path: &Path) -> Result<Image, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Ok(wurld_io::decode_png(&bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .to_image())
}

/// Writes a display-referred picture.
pub fn write_png(path: &Path, image: &Image) -> Result<(), String> {
    let bytes = wurld_io::encode_png(image).map_err(|e| e.to_string())?;
    crate::write_file(path, &bytes)
}

/// The numbered frames of a folder (`000000.png`, ...), in order.
pub fn frame_files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(|e| format!("cannot read {}: {e}", folder.display()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "png"))
        .collect();
    files.sort();
    Ok(files)
}

fn rgb8(image: &Image) -> Vec<u8> {
    image
        .to_srgb8()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect()
}

/// An H.264 file being written a frame at a time.
pub struct Encoder {
    child: Child,
    output: PathBuf,
    size: (u32, u32),
}

impl Encoder {
    /// Starts ffmpeg. Pictures are sRGB; the file is BT.709, tagged, for any player.
    pub fn start(output: &Path, width: u32, height: u32, fps: f64) -> Result<Self, String> {
        Self::start_played(output, width, height, fps, fps)
    }

    /// As [`Encoder::start`], for a file that plays at `play` frames a second:
    /// above `fps`, pictures are held.
    pub fn start_played(output: &Path, width: u32, height: u32, fps: f64, play: f64) -> Result<Self, String> {
        if let Some(folder) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
        }
        let child = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24"])
            .args(["-s", &format!("{width}x{height}"), "-r", &format!("{fps}"), "-i", "-"])
            .args([
                "-vf",
                "scale=in_range=full:out_range=tv:out_color_matrix=bt709,format=yuv420p",
            ])
            .args(["-r", &format!("{play}")])
            .args(["-c:v", "libx264", "-preset", "medium", "-crf", "18"])
            .args([
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-colorspace",
                "bt709",
            ])
            .args(["-color_range", "tv", "-movflags", "+faststart"])
            .arg(output)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start ffmpeg (is it installed?): {e}"))?;
        Ok(Self {
            child,
            output: output.to_path_buf(),
            size: (width, height),
        })
    }

    pub fn frame(&mut self, image: &Image) -> Result<(), String> {
        if (image.width, image.height) != self.size {
            return Err(format!(
                "a {}x{} frame cannot go into a {}x{} film",
                image.width, image.height, self.size.0, self.size.1
            ));
        }
        let stdin = self.child.stdin.as_mut().expect("the pipe was asked for");
        stdin
            .write_all(&rgb8(image))
            .map_err(|e| format!("ffmpeg stopped reading: {e}"))
    }

    pub fn finish(mut self) -> Result<PathBuf, String> {
        drop(self.child.stdin.take());
        let status = self.child.wait().map_err(|e| format!("ffmpeg: {e}"))?;
        if status.success() {
            Ok(self.output)
        } else {
            Err(format!("ffmpeg failed ({status})"))
        }
    }
}

fn run(command: &mut Command, what: &str) -> Result<String, String> {
    let output = command
        .output()
        .map_err(|e| format!("cannot start {what} (is ffmpeg installed?): {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "{what} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Joins a silent film and a sound file into one, without touching the picture.
pub fn mux(picture: &Path, sound: &Path, output: &Path) -> Result<(), String> {
    if let Some(folder) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    }
    run(
        Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(picture)
            .arg("-i")
            .arg(sound)
            .args(["-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy"])
            .args(["-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart"])
            .arg(output),
        "ffmpeg",
    )
    .map(|_| ())
}

/// What ffprobe says about a file's streams: (codec type, seconds).
pub fn streams(file: &Path) -> Result<Vec<(String, f64)>, String> {
    let text = run(
        Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_type,duration"])
            .args(["-of", "csv=p=0"])
            .arg(file),
        "ffprobe",
    )?;
    Ok(text
        .lines()
        .filter_map(|line| {
            let (kind, seconds) = line.trim().split_once(',')?;
            Some((kind.to_owned(), seconds.parse().ok()?))
        })
        .collect())
}

/// Writes interleaved stereo samples as a 16-bit WAV file.
pub fn write_wav(path: &Path, rate: u32, stereo: &[[f32; 2]]) -> Result<(), String> {
    let data = stereo.len() as u32 * 4;
    let mut bytes = Vec::with_capacity(44 + data as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 4).to_le_bytes());
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for frame in stereo {
        for sample in frame {
            let value = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    crate::write_file(path, &bytes)
}

/// Reads a 16-bit PCM WAV file, mono or stereo, as stereo samples with its rate.
pub fn read_wav(path: &Path) -> Result<(u32, Vec<[f32; 2]>), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let fail = |why: &str| format!("{}: {why}", path.display());
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(fail("not a WAV file"));
    }
    let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let long = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let (mut at, mut format) = (12, None);
    while at + 8 <= bytes.len() {
        let (name, size) = (&bytes[at..at + 4], long(at + 4) as usize);
        let body = at + 8;
        if name == b"fmt " && body + 16 <= bytes.len() {
            format = Some((word(body), word(body + 2), long(body + 4), word(body + 14)));
        } else if name == b"data" {
            let (kind, channels, rate, bits) = format.ok_or_else(|| fail("the samples come before their format"))?;
            if kind != 1 || bits != 16 || !(1..=2).contains(&channels) {
                return Err(fail("only 16-bit PCM, mono or stereo, is read"));
            }
            // Streamed files give a size past the end; take what is there.
            let end = body.saturating_add(size).min(bytes.len());
            let sample = |at: usize| i16::from_le_bytes([bytes[at], bytes[at + 1]]) as f32 / 32768.0;
            let step = channels as usize * 2;
            let frames = (body..end.saturating_sub(step - 1))
                .step_by(step)
                .map(|at| [sample(at), sample(at + step - 2)])
                .collect();
            return Ok((rate, frames));
        }
        at = body + size + (size & 1);
    }
    Err(fail("no samples"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_files_have_the_right_header() {
        let folder = std::env::temp_dir().join(format!("wurld-pipeline-wav-{}", std::process::id()));
        let path = folder.join("a.wav");
        write_wav(&path, 48000, &[[0.5, -0.5]; 480]).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes.len(), 44 + 480 * 4);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(i16::from_le_bytes([bytes[44], bytes[45]]), 16384);
        assert_eq!(i16::from_le_bytes([bytes[46], bytes[47]]), -16384);
        let (rate, back) = read_wav(&path).unwrap();
        assert_eq!((rate, back.len()), (48000, 480));
        assert!((back[7][0] - 0.5).abs() < 1e-3 && (back[7][1] + 0.5).abs() < 1e-3);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
