//! Camera rails: sampling a [`Route`] into a camera.

use wurld_core::math::lerp;
use wurld_core::{Camera, Route, RouteKey, Vec3};

/// The camera at `time` seconds along a route: a Catmull-Rom curve through
/// the key positions and targets. Times outside the route hold its ends, or
/// wrap if the route is looped (its last key should then repeat its first).
/// Returns `None` for a route without keys.
pub fn sample_route(route: &Route, time: f32) -> Option<Camera> {
    let keys = &route.keys;
    let (first, last) = (keys.first()?, keys.last()?);
    let duration = last.time - first.time;
    let time = if route.looped && duration > 0.0 {
        first.time + (time - first.time).rem_euclid(duration)
    } else {
        time.clamp(first.time, last.time)
    };
    // The segment [i, i + 1] that contains the time.
    let i = keys.partition_point(|k| k.time <= time).clamp(1, keys.len().max(2) - 1) - 1;
    let key = |offset: isize| -> &RouteKey {
        let index = i as isize + offset;
        // A looped route ends on a copy of its first key, so wrap one short of the end.
        let last = keys.len() as isize - 1;
        let wrapped = if route.looped && last > 0 {
            index.rem_euclid(last)
        } else {
            index.clamp(0, last)
        };
        &keys[wrapped as usize]
    };
    let (a, b) = (key(0), key(1));
    let t = if b.time > a.time {
        (time - a.time) / (b.time - a.time)
    } else {
        0.0
    };
    let spline = |get: fn(&RouteKey) -> Vec3| catmull_rom(get(key(-1)), get(a), get(b), get(key(2)), t);
    Some(Camera {
        name: route.name.clone(),
        position: spline(|k| k.position),
        target: spline(|k| k.target),
        fov: lerp(a.fov, b.fov, t),
        ..Default::default()
    })
}

fn catmull_rom(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let (t2, t3) = (t * t, t * t * t);
    0.5 * (2.0 * p1 + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(looped: bool) -> Route {
        let key = |time: f32, x: f32, fov: f32| RouteKey {
            time,
            position: Vec3::new(x, 2.0, 0.0),
            target: Vec3::new(x, 0.0, -5.0),
            fov,
        };
        Route {
            name: "rail".into(),
            keys: vec![
                key(0.0, 0.0, 40.0),
                key(2.0, 10.0, 40.0),
                key(4.0, 20.0, 60.0),
                key(6.0, 0.0, 40.0),
            ],
            looped,
        }
    }

    #[test]
    fn passes_through_keys_and_holds_ends() {
        let r = route(false);
        let at = |time: f32| sample_route(&r, time).unwrap();
        assert_eq!(at(2.0).position, Vec3::new(10.0, 2.0, 0.0));
        assert_eq!(at(4.0).target, Vec3::new(20.0, 0.0, -5.0));
        assert_eq!(at(-3.0).position, at(0.0).position);
        assert_eq!(at(99.0).position, Vec3::new(0.0, 2.0, 0.0));
        assert_eq!(at(3.0).fov, 50.0);
        let middle = at(1.0).position.x;
        assert!(middle > 3.0 && middle < 7.0, "{middle}");
        // Smooth: small steps in time are small steps in space.
        assert!(at(1.99).position.distance(at(2.01).position) < 0.2);
    }

    #[test]
    fn loops_and_handles_tiny_routes() {
        let r = route(true);
        let at = |time: f32| sample_route(&r, time).unwrap().position;
        assert!(at(7.0).distance(at(1.0)) < 1e-4);
        assert!(sample_route(&Route::default(), 0.0).is_none());
        let single = Route {
            keys: vec![r.keys[1]],
            ..Default::default()
        };
        assert_eq!(sample_route(&single, 5.0).unwrap().position.x, 10.0);
    }
}
