//! Converts the packed figures and motions of the legacy renderer into the
//! `.wchar` and `.wclips` files of the library.
//!
//! ```sh
//! cargo run --release -p wurld-anim --example convert_legacy -- \
//!     --legacy legacy --out library \
//!     --people Male_Adult_01,Female_Adult_02 --clips walk,idle
//! ```
//!
//! `--people all` converts every figure in `legacy/public/people` and
//! `--clips all` every recorded clip. The golf strokes come from the CMU
//! takes in `legacy/src/engine/players/captures.json`; the takes in
//! `round.json` are adapted from Adobe Mixamo exports, whose licence does not
//! allow passing the data on, so they are left alone.

use std::path::{Path, PathBuf};
use wurld_anim::legacy::{Texture, golf_clip, read_moves, read_person, read_takes};
use wurld_anim::pack::{ClipSet, PackMeta};

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn arg(name: &str, default: &str) -> String {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
        .unwrap_or_else(|| default.to_owned())
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("{:>8} bytes  {}", bytes.len(), path.display());
    Ok(())
}

/// `Male_Adult_01` becomes `male-adult-01`.
fn kebab(name: &str) -> String {
    name.to_lowercase().replace('_', "-")
}

fn run() -> Result<(), String> {
    let legacy = PathBuf::from(arg("--legacy", "legacy"));
    let out = PathBuf::from(arg("--out", "library"));
    let people_dir = legacy.join("public/people");
    let wanted_clips = arg("--clips", "walk,idle");
    let people_arg = arg(
        "--people",
        "Male_Adult_01,Female_Adult_02,Business_Male_01,Sports_Female_02",
    );
    let people: Vec<String> = if people_arg == "all" {
        let mut names: Vec<String> = std::fs::read_dir(&people_dir)
            .map_err(|e| format!("cannot list {}: {e}", people_dir.display()))?
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(str::to_owned))
            .filter_map(|n| n.strip_suffix(".bin").map(str::to_owned))
            .filter(|n| n != "male" && n != "female")
            .collect();
        names.sort();
        names
    } else {
        people_arg.split(',').map(str::to_owned).collect()
    };

    let rocketbox = "Microsoft Rocketbox avatar library, https://github.com/microsoft/Microsoft-Rocketbox, \
                     Copyright (c) 2020 Microsoft, as packed by the legacy renderer";
    let mut moves = Vec::new();
    for sex in ["male", "female"] {
        let mut set = read_moves(&read(&people_dir.join(format!("{sex}.bin")))?)?;
        let all = set.clips.clone();
        if wanted_clips != "all" {
            set.clips.retain(|c| wanted_clips.split(',').any(|w| w == c.name));
        }
        let clips = ClipSet {
            meta: PackMeta {
                id: format!("rocketbox/{sex}"),
                name: format!("Rocketbox {sex} motions"),
                licence: "MIT".into(),
                author: "Microsoft".into(),
                source: rocketbox.into(),
            },
            clips: set.clips.clone(),
        };
        write(&out.join(format!("motions/rocketbox/{sex}.wclips")), &clips.encode()?)?;
        let names: Vec<&str> = all.iter().map(|c| c.name.as_str()).collect();
        println!("         {sex} clips available: {}", names.join(", "));
        moves.push(set);
    }

    let mut golfer = None;
    for name in &people {
        // The legacy renderer's rule: the taller hips move like the women's clips.
        let bytes = read(&people_dir.join(format!("{name}.bin")))?;
        let probe = read_person(&bytes, &moves[0], None, PackMeta::default())?;
        let female = probe.skeleton.joints[0].rest.translation.y > 0.91;
        let image = read(&people_dir.join(format!("{name}.webp")))?;
        let mut decoder =
            image_webp::WebPDecoder::new(std::io::Cursor::new(&image)).map_err(|e| format!("{name}.webp: {e}"))?;
        let (width, height) = decoder.dimensions();
        let channels = if decoder.has_alpha() { 4 } else { 3 };
        let mut pixels = vec![0; decoder.output_buffer_size().ok_or("the texture is too large")?];
        decoder
            .read_image(&mut pixels)
            .map_err(|e| format!("{name}.webp: {e}"))?;
        let rgb: Vec<u8> = pixels.chunks_exact(channels).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let texture = Texture {
            width: width as usize,
            height: height as usize,
            rgb: &rgb,
        };
        let meta = PackMeta {
            id: format!("rocketbox/{}", kebab(name)),
            name: name.replace('_', " "),
            licence: "MIT".into(),
            author: "Microsoft".into(),
            source: format!(
                "{rocketbox}. Texture baked to point colours. Moves with the clips of rocketbox/{}.",
                if female { "female" } else { "male" }
            ),
        };
        let character = read_person(&bytes, &moves[usize::from(female)], Some(&texture), meta)?;
        write(
            &out.join(format!("characters/rocketbox/{}.wchar", kebab(name))),
            &character.encode(),
        )?;
        if golfer.is_none() && !female {
            golfer = Some(character.skeleton.clone());
        }
    }

    // Golf: the CMU optical takes, solved onto the first male figure.
    let Some(golfer) = golfer else {
        println!("no male figure was converted, so the golf strokes were skipped");
        return Ok(());
    };
    let takes = read_takes(
        &std::fs::read_to_string(legacy.join("src/engine/players/captures.json")).map_err(|e| e.to_string())?,
    )?;
    let mut clips = Vec::new();
    for (take, name) in [("64_01", "drive"), ("64_12", "putt")] {
        let take = takes
            .get(take)
            .ok_or_else(|| format!("captures.json has no take `{take}`"))?;
        println!(
            "         golf {name}: {:.2} s, impact at {:.3} s",
            take.duration(),
            take.impact_time()
        );
        clips.push(golf_clip(take, &golfer, name, 60.0)?);
    }
    let golf = ClipSet {
        meta: PackMeta {
            id: "cmu/golf".into(),
            name: "CMU golf strokes".into(),
            licence: "LicenseRef-CMU-Mocap".into(),
            author: "Carnegie Mellon University Graphics Lab".into(),
            source: "CMU Graphics Lab Motion Capture Database, mocap.cs.cmu.edu, subject 64, takes 01 (drive, \
                     impact at 2.767 s) and 12 (putt, impact at 2.067 s), created with funding from NSF EIA-0196217. \
                     Reduced to joint targets by legacy/figures/capture.py and solved onto the Rocketbox male \
                     skeleton. The track `Club` is the club: grip position and shaft direction."
                .into(),
        },
        clips,
    };
    write(&out.join("motions/cmu/golf.wclips"), &golf.encode()?)?;
    Ok(())
}
