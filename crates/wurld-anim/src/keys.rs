//! Keyframed channels with easing, for moving things without a skeleton.

use wurld_core::Vec3;
use wurld_core::math::{cos, pow, sin};

/// How a value moves from one key to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Easing {
    Linear,
    /// Starts gently.
    In,
    /// Stops gently.
    Out,
    /// Starts and stops gently.
    InOut,
    /// A smooth curve through all the keys, without stopping at each.
    Smooth,
    /// Holds each key until the next.
    Step,
    /// Overshoots a little and settles back.
    Back,
    /// Bounces to rest, like a dropped ball.
    Bounce,
    /// Springs past the key and rings down.
    Elastic,
}

impl Easing {
    pub const NAMES: [&'static str; 9] = [
        "in_out", "linear", "in", "out", "smooth", "step", "back", "bounce", "elastic",
    ];

    pub fn from_name(name: &str) -> Self {
        match name {
            "linear" => Easing::Linear,
            "in" => Easing::In,
            "out" => Easing::Out,
            "smooth" => Easing::Smooth,
            "step" => Easing::Step,
            "back" => Easing::Back,
            "bounce" => Easing::Bounce,
            "elastic" => Easing::Elastic,
            _ => Easing::InOut,
        }
    }

    /// Maps progress between two keys, 0 to 1, to how far the value has gone.
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear | Easing::Smooth => t,
            Easing::In => t * t * t,
            Easing::Out => 1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t),
            Easing::InOut => t * t * (3.0 - 2.0 * t),
            Easing::Step => 0.0,
            Easing::Back => {
                let (c1, u) = (1.70158, t - 1.0);
                1.0 + (c1 + 1.0) * u * u * u + c1 * u * u
            }
            Easing::Bounce => {
                let (n, d) = (7.5625, 2.75);
                if t < 1.0 / d {
                    n * t * t
                } else if t < 2.0 / d {
                    let u = t - 1.5 / d;
                    n * u * u + 0.75
                } else if t < 2.5 / d {
                    let u = t - 2.25 / d;
                    n * u * u + 0.9375
                } else {
                    let u = t - 2.625 / d;
                    n * u * u + 0.984_375
                }
            }
            Easing::Elastic => {
                if t == 0.0 || t == 1.0 {
                    t
                } else {
                    pow(2.0, -10.0 * t) * sin((t * 10.0 - 0.75) * std::f32::consts::TAU / 3.0) + 1.0
                }
            }
        }
    }
}

/// What a channel does outside its keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    Hold,
    Loop,
    PingPong,
}

impl After {
    pub fn from_name(name: &str) -> Self {
        match name {
            "loop" => After::Loop,
            "ping_pong" => After::PingPong,
            _ => After::Hold,
        }
    }
}

/// Keys of a three-component value over time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Channel {
    /// (seconds, value), in increasing time.
    pub keys: Vec<(f32, Vec3)>,
}

impl Channel {
    /// Parses keys written as `time:x,y,z`, separated by spaces, such as
    /// `0:0,0,0 2:0,1.5,0 3.5:4,0,0`. A key with one number, `2:1.5`, sets
    /// all three components. Empty text is a channel without keys.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut keys = Vec::new();
        for word in text
            .split(|c: char| c.is_whitespace() || c == ';')
            .filter(|w| !w.is_empty())
        {
            let bad = || format!("`{word}` is not a key; write keys as `time:x,y,z`, such as `2:0,1.5,0`");
            let (time, value) = word.split_once(':').ok_or_else(bad)?;
            let time: f32 = time.parse().map_err(|_| bad())?;
            let numbers: Vec<f32> = value
                .split(',')
                .map(|n| n.parse::<f32>())
                .collect::<Result<_, _>>()
                .map_err(|_| bad())?;
            let value = match numbers[..] {
                [v] => Vec3::splat(v),
                [x, y, z] => Vec3::new(x, y, z),
                _ => return Err(bad()),
            };
            if keys.last().is_some_and(|(last, _)| time <= *last) {
                return Err(format!("the key `{word}` is not later than the key before it"));
            }
            keys.push((time, value));
        }
        Ok(Self { keys })
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// The value at `time`, or `None` for a channel without keys.
    pub fn sample(&self, time: f32, easing: Easing, after: After) -> Option<Vec3> {
        let (first, last) = (self.keys.first()?, self.keys.last()?);
        let span = last.0 - first.0;
        let time = match after {
            _ if span <= 0.0 => first.0,
            After::Hold => time.clamp(first.0, last.0),
            After::Loop => first.0 + (time - first.0).rem_euclid(span),
            After::PingPong => {
                let d = (time - first.0).rem_euclid(2.0 * span);
                first.0 + if d > span { 2.0 * span - d } else { d }
            }
        };
        let n = self.keys.len();
        let i = self.keys.partition_point(|k| k.0 <= time).clamp(1, n.max(2) - 1) - 1;
        let j = (i + 1).min(n - 1);
        let (a, b) = (self.keys[i], self.keys[j]);
        let t = if b.0 > a.0 { (time - a.0) / (b.0 - a.0) } else { 0.0 };
        if easing == Easing::Smooth {
            let key = |k: isize| self.keys[k.clamp(0, n as isize - 1) as usize].1;
            let (p0, p3) = (key(i as isize - 1), key(j as isize + 1));
            let (t2, t3) = (t * t, t * t * t);
            return Some(
                0.5 * (2.0 * a.1
                    + (b.1 - p0) * t
                    + (2.0 * p0 - 5.0 * a.1 + 4.0 * b.1 - p3) * t2
                    + (3.0 * a.1 - p0 - 3.0 * b.1 + p3) * t3),
            );
        }
        Some(a.1.lerp(b.1, easing.apply(t)))
    }
}

/// Smooth noise over time, about -1 to 1 per component, for shake and drift.
pub fn wobble(time: f32, frequency: f32, seed: u32) -> Vec3 {
    let at = |k: f32| {
        wurld_core::noise::perlin2(wurld_core::Vec2::new(time * frequency, k * 37.31), seed)
            + 0.5 * wurld_core::noise::perlin2(wurld_core::Vec2::new(time * frequency * 2.13, k * 37.31 + 11.7), seed)
    };
    Vec3::new(at(0.0), at(1.0), at(2.0))
}

/// A unit vector for a compass bearing in degrees: 0 is north (-Z), 90 east (+X).
pub fn bearing(degrees: f32) -> Vec3 {
    let r = degrees.to_radians();
    Vec3::new(sin(r), 0.0, -cos(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_parse_and_report_mistakes() {
        let channel = Channel::parse("0:0,0,0  2:0,1.5,0; 3.5:4").unwrap();
        assert_eq!(
            channel.keys,
            vec![
                (0.0, Vec3::ZERO),
                (2.0, Vec3::new(0.0, 1.5, 0.0)),
                (3.5, Vec3::splat(4.0))
            ]
        );
        assert!(Channel::parse("").unwrap().is_empty());
        assert!(Channel::parse("1:2,3").unwrap_err().contains("time:x,y,z"));
        assert!(Channel::parse("abc").is_err());
        assert!(Channel::parse("1:0 1:1").unwrap_err().contains("not later"));
        assert_eq!(Channel::default().sample(0.0, Easing::Linear, After::Hold), None);
    }

    #[test]
    fn easing_shapes_the_move() {
        let channel = Channel::parse("0:0 2:10 4:0").unwrap();
        let x = |time: f32, easing| channel.sample(time, easing, After::Hold).unwrap().x;
        assert_eq!(x(1.0, Easing::Linear), 5.0);
        assert!(x(0.5, Easing::InOut) < 2.0 && x(1.5, Easing::InOut) > 8.0);
        assert!(x(0.5, Easing::In) < x(0.5, Easing::Linear) && x(0.5, Easing::Out) > x(0.5, Easing::Linear));
        assert_eq!((x(1.9, Easing::Step), x(2.0, Easing::Step)), (0.0, 10.0));
        assert!(x(1.5, Easing::Back) > 10.0, "back overshoots");
        assert!(x(0.3, Easing::Elastic) > 10.0, "elastic springs past");
        assert!((x(2.0, Easing::Smooth) - 10.0).abs() < 1e-5 && x(1.9, Easing::Smooth) > 9.5);
        for easing in Easing::NAMES.map(Easing::from_name) {
            assert_eq!(
                easing.apply(1.0),
                if easing == Easing::Step { 0.0 } else { 1.0 },
                "{easing:?}"
            );
            assert!(easing.apply(0.0).abs() < 1e-6, "{easing:?}");
        }
        assert_eq!((x(-1.0, Easing::Linear), x(9.0, Easing::Linear)), (0.0, 0.0));
        let looped = |time: f32, after| channel.sample(time, Easing::Linear, after).unwrap().x;
        assert_eq!(looped(5.0, After::Loop), 5.0);
        assert_eq!(looped(5.0, After::PingPong), 5.0);
        assert_eq!(looped(7.0, After::PingPong), 5.0);
    }

    #[test]
    fn wobble_is_smooth_and_seeded() {
        let (a, b) = (wobble(1.0, 2.0, 3), wobble(1.01, 2.0, 3));
        assert!((a - b).length() < 0.1 && a != b);
        assert_ne!(wobble(1.0, 2.0, 3), wobble(1.0, 2.0, 4));
        assert!(a.x != a.y && a.abs().max_element() < 1.6);
        assert!((bearing(90.0) - Vec3::X).length() < 1e-6 && (bearing(0.0) - Vec3::NEG_Z).length() < 1e-6);
    }
}
