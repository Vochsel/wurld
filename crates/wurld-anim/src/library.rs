//! Finding characters and motions by id.
//!
//! A character id such as `rocketbox/male-adult-01` is the file
//! `library/characters/rocketbox/male-adult-01.wchar`. A clip id such as
//! `rocketbox/male/walk` is the clip `walk` in
//! `library/motions/rocketbox/male.wclips`, and an id ending in `.bvh` is a
//! BVH file under `library/motions`.
//!
//! The samples in the repository are built into the crate (feature
//! `samples`, on by default), so they load in the browser and in tests. Any
//! other id is read from the library folder on disk: the folder named by the
//! environment variable `WURLD_LIBRARY`, or the nearest `library` folder
//! beside or above the working directory. Files are read once and kept.

use crate::bvh::Bvh;
use crate::pack::{Character, ClipSet};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};
use wurld_core::{Clip, Skeleton};

#[cfg(feature = "samples")]
macro_rules! sample {
    ($path:literal) => {
        ($path, include_bytes!(concat!("../../../library/", $path)).as_slice())
    };
}

/// Library files built into the crate, by path under `library/`.
#[cfg(feature = "samples")]
const SAMPLES: &[(&str, &[u8])] = &[
    sample!("characters/fairway/01.wchar"),
    sample!("characters/fairway/03.wchar"),
    sample!("characters/fairway/04.wchar"),
    sample!("characters/fairway/05.wchar"),
    sample!("characters/rocketbox/male-adult-01.wchar"),
    sample!("characters/rocketbox/female-adult-02.wchar"),
    sample!("characters/rocketbox/business-male-01.wchar"),
    sample!("characters/rocketbox/sports-female-02.wchar"),
    sample!("motions/rocketbox/male.wclips"),
    sample!("motions/rocketbox/female.wclips"),
    sample!("motions/cmu/golf.wclips"),
    sample!("motions/cmu/fairway.wclips"),
    sample!("motions/wurld/walk.bvh"),
];

#[cfg(not(feature = "samples"))]
const SAMPLES: &[(&str, &[u8])] = &[];

fn check_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.contains('\\') || id.split('/').any(|part| part.is_empty() || part.starts_with('.')) {
        return Err(format!("`{id}` is not a library id; ids look like `source/name`"));
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn read_disk(path: &str) -> Option<Vec<u8>> {
    let library = match std::env::var_os("WURLD_LIBRARY") {
        Some(folder) => std::path::PathBuf::from(folder),
        None => {
            let start = std::env::current_dir().ok()?;
            start
                .ancestors()
                .map(|dir| dir.join("library"))
                .find(|dir| dir.join("characters").is_dir() || dir.join("motions").is_dir())?
        }
    };
    std::fs::read(library.join(path)).ok()
}

#[cfg(target_arch = "wasm32")]
fn read_disk(_path: &str) -> Option<Vec<u8>> {
    None
}

/// The bytes of a library file: built in, or from disk.
fn read(path: &str) -> Option<std::borrow::Cow<'static, [u8]>> {
    match SAMPLES.iter().find(|(p, _)| *p == path) {
        Some((_, bytes)) => Some(std::borrow::Cow::Borrowed(*bytes)),
        None => read_disk(path).map(std::borrow::Cow::Owned),
    }
}

fn cached<T: Send + Sync + 'static>(
    cache: &'static OnceLock<Mutex<BTreeMap<String, Arc<T>>>>,
    key: &str,
    load: impl FnOnce() -> Result<T, String>,
) -> Result<Arc<T>, String> {
    let cache = cache.get_or_init(Default::default);
    if let Some(found) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(key) {
        return Ok(found.clone());
    }
    let loaded = Arc::new(load()?);
    cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key.to_owned(), loaded.clone());
    Ok(loaded)
}

fn ids(folder: &str, extension: &str) -> Vec<String> {
    SAMPLES
        .iter()
        .filter_map(|(path, _)| path.strip_prefix(folder)?.strip_suffix(extension))
        .map(str::to_owned)
        .collect()
}

/// The character with this id.
pub fn character(id: &str) -> Result<Arc<Character>, String> {
    static CACHE: OnceLock<Mutex<BTreeMap<String, Arc<Character>>>> = OnceLock::new();
    check_id(id)?;
    cached(&CACHE, id, || {
        let bytes = read(&format!("characters/{id}.wchar")).ok_or_else(|| {
            format!(
                "there is no character `{id}`; the built-in ones are: {}",
                character_ids().join(", ")
            )
        })?;
        Character::decode(&bytes).map_err(|e| format!("character `{id}`: {e}"))
    })
}

/// The ids of the characters built into the crate.
pub fn character_ids() -> Vec<String> {
    ids("characters/", ".wchar")
}

fn clip_set(id: &str) -> Result<Arc<ClipSet>, String> {
    static CACHE: OnceLock<Mutex<BTreeMap<String, Arc<ClipSet>>>> = OnceLock::new();
    cached(&CACHE, id, || {
        let bytes = read(&format!("motions/{id}.wclips")).ok_or_else(|| format!("there is no motion set `{id}`"))?;
        ClipSet::decode(&bytes).map_err(|e| format!("motion set `{id}`: {e}"))
    })
}

/// A BVH file of the library, scaled to metres by `scale`.
pub fn bvh(id: &str, scale: f32) -> Result<Arc<Bvh>, String> {
    static CACHE: OnceLock<Mutex<BTreeMap<String, Arc<Bvh>>>> = OnceLock::new();
    check_id(id)?;
    cached(&CACHE, &format!("{id}@{scale}"), || {
        let bytes = read(&format!("motions/{id}")).ok_or_else(|| format!("there is no motion file `{id}`"))?;
        let text = std::str::from_utf8(&bytes).map_err(|_| format!("`{id}` is not text"))?;
        let name = id.rsplit('/').next().unwrap_or(id).trim_end_matches(".bvh");
        crate::bvh::parse(text, name, scale).map_err(|e| format!("`{id}`: {e}"))
    })
}

/// The clip with this id: `<set>/<clip>` for a clip of a `.wclips` set, or a
/// path ending in `.bvh`. `scale` applies to BVH files only.
pub fn clip(id: &str, scale: f32) -> Result<Arc<Clip>, String> {
    check_id(id)?;
    if id.ends_with(".bvh") {
        return Ok(Arc::new(bvh(id, scale)?.clip.clone()));
    }
    let unknown = || {
        format!(
            "there is no clip `{id}`; the built-in ones are: {}",
            clip_ids().join(", ")
        )
    };
    let (set, name) = id.rsplit_once('/').ok_or_else(unknown)?;
    let set = clip_set(set).map_err(|_| unknown())?;
    set.clip(name).cloned().map(Arc::new).ok_or_else(unknown)
}

/// The ids of the clips built into the crate.
pub fn clip_ids() -> Vec<String> {
    let mut out = Vec::new();
    for set in ids("motions/", ".wclips") {
        if let Ok(loaded) = clip_set(&set) {
            out.extend(loaded.clips.iter().map(|c| format!("{set}/{}", c.name)));
        }
    }
    out.extend(ids("motions/", ".bvh").iter().map(|id| format!("{id}.bvh")));
    out
}

/// The skeleton that goes with an id: a character's, or a BVH file's.
pub fn skeleton(id: &str, scale: f32) -> Result<Arc<Skeleton>, String> {
    if id.ends_with(".bvh") {
        Ok(Arc::new(bvh(id, scale)?.skeleton.clone()))
    } else {
        Ok(Arc::new(character(id)?.skeleton.clone()))
    }
}

#[cfg(all(test, feature = "samples"))]
mod tests {
    use super::*;
    use crate::clip::{natural_speed, sample_with_root_motion};
    use crate::ik::lowest_foot;
    use crate::legacy::CLUB_TRACK;
    use crate::pose::{sample_clip, world_transforms};
    use crate::retarget::roles;
    use crate::skin::skin;
    use wurld_core::Vec3;

    #[test]
    fn sample_characters_load_and_stand_on_the_ground() {
        assert_eq!(character_ids().len(), 8);
        for id in character_ids() {
            let character = character(&id).unwrap();
            if id.starts_with("fairway/") {
                assert!(character.meta.licence.contains("CC0-1.0") && character.meta.licence.contains("MIT"));
                assert_eq!(character.lods.len(), 3);
                assert!(character.lods[0].len() <= 22_000 * 3);
            } else {
                assert_eq!(character.meta.licence, "MIT", "{id}");
            }
            let gripping = matches!(id.as_str(), "fairway/01" | "fairway/03");
            assert_eq!(character.skeleton.joints.len(), if gripping { 40 } else { 34 });
            assert_eq!(
                roles(&character.skeleton).len(),
                22,
                "{id}: every main joint has a role"
            );
            let geo = character.geometry(0);
            geo.validate().unwrap();
            let bounds = geo.bounds();
            assert!(
                bounds.min.y.abs() < 0.02 && bounds.max.y > 1.5 && bounds.max.y < 2.0,
                "{id}: {bounds:?}"
            );
            assert!(
                geo.num_prims() > 5000 && character.geometry(2).num_prims() < 1500,
                "{id}"
            );
            // Left is +X and the figure faces +Z.
            let (p, _) = world_transforms(&character.skeleton, &crate::pose::rest_pose(&character.skeleton));
            let r = roles(&character.skeleton);
            assert!(p[r["l_hand"]].x > 0.5 && p[r["l_toe"]].z > p[r["l_foot"]].z, "{id}");
        }
        assert!(character("rocketbox/nobody").unwrap_err().contains("male-adult-01"));
        assert!(character("../secrets").is_err());
    }

    #[test]
    fn recorded_walk_moves_the_figure_without_sinking() {
        let character = character("rocketbox/male-adult-01").unwrap();
        let walk = clip("rocketbox/male/walk", 1.0).unwrap();
        assert!(walk.looped && (walk.duration - 1.2).abs() < 1e-3);
        assert!((natural_speed(&walk, &character.skeleton) - 1.012).abs() < 0.01);
        let rest = character.geometry(1);
        for k in 0..12 {
            let pose = sample_with_root_motion(&walk, &character.skeleton, k as f32 * 0.1);
            let low = lowest_foot(&character.skeleton, &pose);
            assert!(low > -0.03 && low < 0.12, "feet at {low}");
            let skinned = skin(&rest, &character.skeleton, &pose).unwrap();
            let bounds = skinned.bounds();
            assert!(
                bounds.min.y > -0.06 && bounds.max.y > 1.6 && bounds.max.y < 1.95,
                "{bounds:?}"
            );
            assert!(bounds.size().x < 1.0, "arms are down while walking: {bounds:?}");
        }
        assert!(clip("rocketbox/female/idle", 1.0).unwrap().duration > 10.0);
        assert!(
            clip("rocketbox/male/moonwalk", 1.0)
                .unwrap_err()
                .contains("rocketbox/male/walk")
        );
    }

    #[test]
    fn fitted_fingers_wrap_the_handle_in_mesh_space() {
        for (player, shot, hit) in [("fairway/01", "drive", 188), ("fairway/03", "putt", 140)] {
            let body = character(player).unwrap();
            let rig = &body.skeleton;
            let stroke = clip(&format!("cmu/fairway/{shot}"), 1.0).unwrap();
            let club = stroke.tracks.iter().find(|t| t.joint == CLUB_TRACK).unwrap();
            for frame in [0, hit - 36, hit, hit + 10, hit + 70] {
                let pose = sample_clip(&stroke, rig, club.times[frame]);
                let matrices = crate::skin::skin_matrices(rig, &pose);
                let shaft = club.rotations[frame] * Vec3::Y;
                for name in ["L Grip", "R Grip"] {
                    let grip = rig.joint_index(name).unwrap();
                    let mut near = 0;
                    for (i, p) in body.positions.iter().enumerate() {
                        if body.bone_index[i][0] as usize == grip && body.bone_weight[i][0] == 255 {
                            let offset = matrices[grip].transform_point3(*p) - club.translations[frame];
                            let radius = offset.cross(shaft).length();
                            assert!((0.012..0.043).contains(&radius), "{shot} {name} at {frame}, {radius} m");
                            near += usize::from(radius < 0.013);
                        }
                    }
                    assert!(near > 4, "{shot} {name} misses the shaft");
                }
            }
        }
    }

    #[test]
    fn golf_drive_swings_the_club_through_the_ball() {
        let character = character("rocketbox/male-adult-01").unwrap();
        let drive = clip("cmu/golf/drive", 1.0).unwrap();
        assert!(!drive.looped && drive.duration > 3.5);
        let club = drive.tracks.iter().find(|t| t.joint == CLUB_TRACK).unwrap();
        // The head of a 1.1 m club: low at address and impact, high at the top of the backswing.
        let head = |time: f32| {
            let key = crate::pose::sample_track(club, time, Default::default());
            key.translation + key.rotation * Vec3::Y * 1.1
        };
        assert!(head(0.0).y < 0.15, "{}", head(0.0));
        assert!(head(2.767).y < 0.15 && head(2.767).z > 0.5, "{}", head(2.767));
        assert!(head(2.4).y > 1.5, "{}", head(2.4));
        // Hands stay on the grip and feet on the ground through the swing.
        let r = roles(&character.skeleton);
        for k in 0..30 {
            let time = k as f32 * 0.12;
            let (p, _) = world_transforms(&character.skeleton, &sample_clip(&drive, &character.skeleton, time));
            let grip = crate::pose::sample_track(club, time, Default::default()).translation;
            assert!(
                p[r["l_hand"]].distance(grip) < 0.2,
                "left hand {} from the grip at {time}",
                p[r["l_hand"]].distance(grip)
            );
            assert!(p[r["l_foot"]].y < 0.2 && p[r["l_foot"]].y > 0.03);
        }
    }

    #[test]
    fn bvh_sample_loads_with_its_skeleton() {
        let walk = clip("wurld/walk.bvh", 1.0).unwrap();
        let skeleton = skeleton("wurld/walk.bvh", 1.0).unwrap();
        assert!(walk.duration > 0.8 && skeleton.joints.len() == 27);
        assert!(clip_ids().contains(&"wurld/walk.bvh".to_owned()) && clip_ids().contains(&"cmu/golf/putt".to_owned()));
        assert_eq!(
            super::skeleton("rocketbox/male-adult-01", 1.0).unwrap().joints[0].name,
            "Pelvis"
        );
    }
}
