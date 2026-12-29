//! The `character` node, and the cast that ships with the library.

use crate::character::{Character, CharacterPose, CharacterSpec};
use crate::face::Expression;
use crate::perform::Performance;
use crate::rig::{Stance, turn};
use std::sync::{Arc, Mutex};
use wurld_core::math::lerp;
use wurld_core::{Geometry, Mat4, Vec3};
use wurld_graph::{NodeDef, ParamDef, Registry};

/// The characters in `library/characters`, by name.
pub const CAST: [(&str, &str); 6] = [
    ("pip", include_str!("../../../library/characters/pip.json")),
    ("barnaby", include_str!("../../../library/characters/barnaby.json")),
    ("juno", include_str!("../../../library/characters/juno.json")),
    ("odile", include_str!("../../../library/characters/odile.json")),
    ("grub", include_str!("../../../library/characters/grub.json")),
    ("moss", include_str!("../../../library/characters/moss.json")),
];

/// Reads a character's description.
pub fn read_spec(text: &str) -> Result<CharacterSpec, String> {
    serde_json::from_str(text).map_err(|e| format!("character: {e}"))
}

/// Thins hair and yarn to a share of their number, widening what is left so
/// that the character keeps its colour and coverage.
pub fn thin(spec: &mut CharacterSpec, quality: f32) {
    let q = quality.clamp(0.01, 1.0);
    let wider = 1.0 / q.sqrt();
    let share = |n: &mut usize| *n = (*n as f32 * q).ceil() as usize;
    if let Some(hair) = &mut spec.hair {
        share(&mut hair.strands);
        hair.radius *= wider;
    }
    for pelt in &mut spec.pelts {
        share(&mut pelt.strands);
        pelt.radius *= wider;
    }
    if let Some(sweater) = &mut spec.sweater {
        share(&mut sweater.fuzz);
        sweater.coarse |= q < 0.25;
    }
}

/// Reads channels written as `mouthSmile 0.6, jawOpen 0.2`.
pub fn read_expression(text: &str) -> Result<Expression, String> {
    let mut e = Expression::default();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (name, value) = part
            .split_once([' ', '='])
            .ok_or(format!("`{part}`: write a channel and a value, such as `jawOpen 0.3`"))?;
        if !Expression::is_channel(name) {
            return Err(format!("`{name}` is not a face channel"));
        }
        e.set(
            name,
            value
                .trim()
                .parse()
                .map_err(|_| format!("`{part}`: the value is not a number"))?,
        );
    }
    Ok(e)
}

/// The characters built last. Building takes seconds and posing does not, so
/// an animated cook must not build again on every frame.
fn built(spec: CharacterSpec, detail: f32) -> Arc<Character> {
    type Entry = (CharacterSpec, f32, Arc<Character>);
    static RECENT: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
    let find = |list: &Vec<Entry>| list.iter().find(|e| e.0 == spec && e.1 == detail).map(|e| e.2.clone());
    if let Some(who) = find(&RECENT.lock().unwrap_or_else(|e| e.into_inner())) {
        return who;
    }
    let who = Arc::new(Character::build(&spec, detail));
    let mut list = RECENT.lock().unwrap_or_else(|e| e.into_inner());
    if list.len() >= 8 {
        list.remove(0);
    }
    list.push((spec, detail, who.clone()));
    who
}

pub fn register(registry: &mut Registry) {
    let mut names: Vec<&str> = CAST.iter().map(|c| c.0).collect();
    names.push("custom");
    registry.add(
        NodeDef::new("character", "character", "A whole character: skin, eyes, teeth, hair and clothes, posed or performing. The face looks along +Z.")
            .param(ParamDef::choice("who", &names).doc("Who it is. `custom` uses `spec` alone."))
            .param(ParamDef::string("spec", "").doc("A character file's JSON, for `custom`. See `library/characters`."))
            .param(ParamDef::float("quality", 1.0).range(0.02, 1.0).doc("Share of the hair and fibres to grow, and fineness of the skin. 1 is for close-ups."))
            .param(ParamDef::string("expression", "").doc("Face channels, such as `mouthSmile 0.6, jawOpen 0.2`. Names are ARKit's; without Left or Right they set both sides."))
            .param(ParamDef::vec3("head", [0.0; 3]).doc("Turn of the head in degrees: yaw to the character's left, pitch down, roll."))
            .param(ParamDef::vec3("look", [0.0, 0.0, 2.0]).doc("Point the eyes look at, in metres from the middle of the head at rest."))
            .param(ParamDef::string("pose", "").doc("How the body is held, such as `right wave, left hip, weight 0.6`, `sit` or `walk 0.25`."))
            .param(ParamDef::choice("origin", &["head", "feet"]).doc("What is at the origin: the middle of the head at rest, or the ground between the feet."))
            .param(ParamDef::float("breath", 0.5).range(0.0, 1.0).doc("How full the lungs are."))
            .param(ParamDef::string("performance", "").doc("A performance's JSON. When it is set it drives the face, head, eyes and breath."))
            .param(ParamDef::float("time", 0.0).doc("Seconds into the performance. Use `=$T` to play it."))
            .param(ParamDef::bool("motion", true).doc("Adds the velocity attribute `v` to a performance, for motion blur."))
            .cook(|c| {
                let mut spec = match CAST.iter().find(|p| p.0 == c.str("who")) {
                    Some((_, text)) => read_spec(text)?,
                    None => read_spec(c.str("spec"))?,
                };
                let quality = c.f32("quality").clamp(0.02, 1.0);
                thin(&mut spec, quality);
                let who = built(spec, lerp(0.42, 0.10, quality.sqrt()));
                let stance = Stance::read(c.str("pose"))?;
                let feet = c.str("origin") == "feet";
                let stand = |geo: &mut Geometry| {
                    if feet {
                        geo.transform(&Mat4::from_translation(Vec3::NEG_Y * who.floor()));
                    }
                };
                if c.str("performance").is_empty() {
                    let head = turn(c.vec3("head"));
                    let mut pose = CharacterPose { expression: read_expression(c.str("expression"))?, head, trail: head, breath: c.f32("breath"), stance, ..Default::default() };
                    who.look_from(&mut pose, c.vec3("look"));
                    let mut geo = who.pose(&pose);
                    stand(&mut geo);
                    return Ok(geo.into());
                }
                let acting = Performance::from_json(c.str("performance"))?;
                let t = c.f32("time");
                let mut geo: Geometry = who.pose(&acting.pose(&who, t));
                if c.bool("motion") {
                    const STEP: f32 = 1.0 / 96.0;
                    let next = who.pose(&acting.pose(&who, t + STEP));
                    let v = geo.positions().iter().zip(next.positions()).map(|(a, b)| (*b - *a) / STEP).collect::<Vec<Vec3>>();
                    geo.points_mut().set("v", v).expect("one velocity per point");
                }
                stand(&mut geo);
                Ok(geo.into())
            }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quick(name: &str) -> Character {
        let text = CAST.iter().find(|c| c.0 == name).unwrap().1;
        let mut spec = read_spec(text).unwrap();
        thin(&mut spec, 0.02);
        Character::build(&spec, 0.42)
    }

    #[test]
    fn the_cast_builds_and_every_pose_has_the_same_points() {
        for (name, _) in CAST {
            let who = quick(name);
            let rest = who.pose(&CharacterPose::default());
            rest.validate().unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(
                rest.positions().iter().all(|p| p.is_finite() && p.length() < 2.0),
                "{name} has stray points"
            );
            let expression = read_expression("jawOpen 1, mouthSmile 1, eyeBlink 1, browInnerUp 1").unwrap();
            let wild = who.pose(&CharacterPose {
                expression,
                ..Default::default()
            });
            assert_eq!(rest.num_points(), wild.num_points(), "{name}");
            assert!(
                wild.positions().iter().all(|p| p.is_finite()),
                "{name} breaks when posed"
            );
        }
    }

    #[test]
    fn a_performance_holds_its_keys_and_blinks() {
        let who = quick("pip");
        let acting = Performance::from_json(
            r#"{ "life": 0, "blink_every": 0, "blinks": [2], "keys": [
                { "at": 0, "face": { "mouthSmile": 0 } }, { "at": 1, "ease": 0.5, "face": { "mouthSmile": 1 } } ] }"#,
        )
        .unwrap();
        let smile = |t: f32| acting.pose(&who, t).expression.get("mouthSmileLeft");
        assert_eq!((smile(0.2), smile(1.5)), (0.0, 1.0));
        assert!((smile(0.75) - 0.5).abs() < 0.01);
        assert_eq!(acting.pose(&who, 1.5).expression.get("eyeBlinkLeft"), 0.0);
        assert!(acting.pose(&who, 2.09).expression.get("eyeBlinkLeft") > 0.95);
        assert!(Performance::from_json(r#"{ "keys": [{ "face": { "grin": 1 } }] }"#).is_err());
    }

    #[test]
    fn expressions_reject_unknown_channels() {
        assert_eq!(
            read_expression("jawOpen=0.5, mouthSmile 0.25")
                .unwrap()
                .get("mouthSmileRight"),
            0.25
        );
        assert!(read_expression("grin 1").is_err() && read_expression("jawOpen").is_err());
    }
}
