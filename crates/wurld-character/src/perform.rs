//! Performance: keyed acting, with the small involuntary things added.
//!
//! A [`Performance`] is a list of keys for the face channels, the head and the
//! gaze. Blinks, darting eyes, breathing and drift are generated on top, so a
//! handful of keys already looks alive.

use crate::character::{Character, CharacterPose};
use crate::face::Expression;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wurld_core::hash::rand01;
use wurld_core::math::{sin, smoothstep};
use wurld_core::noise::perlin3;
use wurld_core::{Quat, Vec3};

/// One held moment. Values not named keep the last key that named them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Key {
    /// When the face arrives here, in seconds.
    pub at: f32,
    /// Seconds spent getting here from the previous key.
    pub ease: f32,
    /// Face channels, by name. A name without a side sets both.
    pub face: BTreeMap<String, f32>,
    /// Turn of the head in degrees: yaw to the character's left, pitch down, roll to the left shoulder.
    pub head: Option<Vec3>,
    /// A point to look at, in metres in head space (+Z is ahead of the face at rest).
    pub look: Option<Vec3>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Performance {
    pub keys: Vec<Key>,
    /// Extra blinks, at these times. Others come by themselves.
    pub blinks: Vec<f32>,
    /// Average seconds between the blinks that come by themselves. 0 turns them off.
    pub blink_every: f32,
    /// Breaths per minute.
    pub breaths: f32,
    /// Size of the small unplanned movements.
    pub life: f32,
    pub seed: u32,
}

impl Default for Performance {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            blinks: Vec::new(),
            blink_every: 3.4,
            breaths: 17.0,
            life: 1.0,
            seed: 1,
        }
    }
}

/// How shut a blink is `t` seconds after it starts: quick down, slower up.
fn blink(t: f32) -> f32 {
    smoothstep(0.0, 0.075, t) * (1.0 - smoothstep(0.10, 0.27, t))
}

impl Performance {
    /// Reads a performance and checks the names of its face channels.
    pub fn from_json(text: &str) -> Result<Self, String> {
        let p: Self = serde_json::from_str(text).map_err(|e| format!("performance: {e}"))?;
        for name in p.keys.iter().flat_map(|k| k.face.keys()) {
            if !Expression::is_channel(name) {
                return Err(format!("performance: `{name}` is not a face channel"));
            }
        }
        Ok(p)
    }

    /// The value of a track at `t`, easing between the keys that set it.
    fn track<T: Copy>(&self, t: f32, start: T, get: impl Fn(&Key) -> Option<T>, mix: impl Fn(T, T, f32) -> T) -> T {
        let mut value = start;
        for key in &self.keys {
            if let Some(goal) = get(key) {
                let from = key.at - key.ease.max(1e-3);
                if t <= from {
                    break;
                }
                value = mix(value, goal, smoothstep(from, key.at, t));
            }
        }
        value
    }

    fn head_at(&self, t: f32) -> Quat {
        let d = self.track(t, Vec3::ZERO, |k| k.head, |a, b, s| a.lerp(b, s));
        let n = |s: u32| perlin3(Vec3::new(t * 0.55, s as f32 * 9.1, 0.0), self.seed + 200 + s) * self.life;
        let d = d + Vec3::new(n(0) * 2.2, n(1) * 1.6, n(2) * 1.4);
        Quat::from_rotation_y(d.x.to_radians())
            * Quat::from_rotation_x(d.y.to_radians())
            * Quat::from_rotation_z(-d.z.to_radians())
    }

    /// The character's pose at `t` seconds.
    pub fn pose(&self, who: &Character, t: f32) -> CharacterPose {
        let mut e = Expression::default();
        let names: std::collections::BTreeSet<&String> = self.keys.iter().flat_map(|k| k.face.keys()).collect();
        for name in names {
            e.set(
                name,
                self.track(t, 0.0, |k| k.face.get(name).copied(), |a, b, s| a + (b - a) * s),
            );
        }
        let head = self.head_at(t);

        // The eyes jump rather than glide, and never rest quite still.
        let target = self.track(
            t,
            Vec3::new(0.0, 0.0, 2.0),
            |k| k.look,
            |a, b, s| a.lerp(b, smoothstep(0.0, 0.55, s)),
        );
        let dart = (t * 1.7 + 0.6 * perlin3(Vec3::X * t * 0.8, self.seed + 90)).floor() as i32 as u32;
        let jitter = |k: u32| (rand01(self.seed + k, dart) - 0.5) * 0.035 * self.life * target.length();
        who.look_at(&mut e, head, target + Vec3::new(jitter(91), jitter(92), 0.0));

        let mut shut = self.blinks.iter().map(|b| blink(t - b)).fold(0.0f32, f32::max);
        if self.blink_every > 0.0 {
            for i in 0..=(t / self.blink_every) as u32 + 1 {
                let at = (i as f32 + 0.15 + 0.7 * rand01(self.seed + 93, i)) * self.blink_every;
                // Leave room round the blinks that were asked for.
                if self.blinks.iter().all(|b| (b - at).abs() > 0.8) {
                    shut = shut.max(blink(t - at));
                }
            }
        }
        for side in ["eyeBlinkLeft", "eyeBlinkRight"] {
            e.set(side, e.get(side).max(shut));
        }
        let phase = t * self.breaths / 60.0 * std::f32::consts::TAU;
        // The hair trails behind the head like a damped spring.
        let mut trail = Quat::from_xyzw(0.0, 0.0, 0.0, 0.0);
        for i in 0..24 {
            let back = i as f32 * 0.03;
            let weight = wurld_core::math::exp(-back * 5.0) * wurld_core::math::cos(back * 11.0);
            let q = self.head_at((t - back).max(0.0));
            trail = trail + if q.dot(head) < 0.0 { q * -weight } else { q * weight };
        }
        CharacterPose {
            expression: e,
            head,
            trail: trail.normalize(),
            breath: 0.5 + 0.5 * sin(phase),
        }
    }
}
