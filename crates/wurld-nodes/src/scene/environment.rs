//! The sun, the sky and the weather of a scene.

use super::base_scene;
use wurld_core::math::{atan2, cos, exp, lerp, pow, sin, smoothstep};
use wurld_core::{Clouds, Environment, Fog, Sky, Sun, Vec2, Vec3};
use wurld_graph::{Cook, NodeDef, ParamDef, Registry, ValueType};

/// Where the sun stands: compass azimuth and elevation in degrees.
///
/// `hour` is local clock time and `utc_offset` the clock's offset from UTC in
/// hours (11 for Sydney in summer). Accurate to about a degree, which is
/// what a low-order fit of the equation of time and the declination gives.
pub(crate) fn sun_position(latitude: f32, longitude: f32, day_of_year: f32, hour: f32, utc_offset: f32) -> (f32, f32) {
    let tau = std::f32::consts::TAU;
    let declination = 23.45f32.to_radians() * sin(tau * (284.0 + day_of_year) / 365.0);
    let b = tau * (day_of_year - 81.0) / 364.0;
    let equation_of_time = 9.87 * sin(2.0 * b) - 7.53 * cos(b) - 1.5 * sin(b); // minutes
    let solar_time = hour + (4.0 * (longitude - 15.0 * utc_offset) + equation_of_time) / 60.0;
    let hour_angle = (15.0 * (solar_time - 12.0)).to_radians();
    let phi = latitude.to_radians();
    let up = sin(phi) * sin(declination) + cos(phi) * cos(declination) * cos(hour_angle);
    let elevation = atan2(up, (1.0 - up * up).max(0.0).sqrt());
    let azimuth = atan2(
        -cos(declination) * sin(hour_angle),
        sin(declination) * cos(phi) - cos(declination) * sin(phi) * cos(hour_angle),
    );
    (azimuth.to_degrees().rem_euclid(360.0), elevation.to_degrees())
}

/// Day of the year, 1 to 365, from a month and a day of the month.
pub(crate) fn day_of_year(month: i32, day: i32) -> f32 {
    const BEFORE: [i32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    (BEFORE[(month.clamp(1, 12) - 1) as usize] + day.clamp(1, 31)) as f32
}

/// The colour of direct sunlight after its path through the air: white
/// overhead, amber near the horizon. `haze` thickens the air (1 is clear).
pub(crate) fn sunlight(elevation: f32, haze: f32) -> Vec3 {
    let e = elevation.max(0.0);
    // Kasten and Young's air mass: 1 overhead, about 38 at the horizon.
    let air_mass = 1.0 / (sin(e.to_radians()) + 0.50572 * pow(e + 6.07995, -1.6364));
    let depth = Vec3::new(0.035, 0.075, 0.16) * haze;
    let through = |d: f32| exp(-d * air_mass) / exp(-d);
    Vec3::new(through(depth.x), through(depth.y), through(depth.z)) * Vec3::new(1.0, 0.97, 0.92)
}

/// What a weather preset says about the sky.
struct Weather {
    /// Fraction of the sky under cloud.
    cloud: f32,
    /// How much of the direct sun the cloud takes away, 0 to 1.
    deck: f32,
    turbidity: f32,
    /// Fog per metre at the ground.
    fog: f32,
    /// Extra fog at dawn, burnt off by mid-morning.
    morning: f32,
    fog_falloff: f32,
    cloud_base: f32,
    cloud_depth: f32,
    sky: f32,
    /// Wind speed in metres per second.
    wind: f32,
}

pub(crate) const WEATHERS: [&str; 7] = ["clear", "coastal", "mist", "overcast", "rain", "golden_hour", "night"];

fn weather(name: &str) -> Weather {
    // Cloud cover, bases and depths follow `legacy/src/engine/conditions.js`.
    let w = |cloud, deck, turbidity, fog, morning, fog_falloff, cloud_base, cloud_depth, sky, wind| Weather {
        cloud,
        deck,
        turbidity,
        fog,
        morning,
        fog_falloff,
        cloud_base,
        cloud_depth,
        sky,
        wind,
    };
    match name {
        "coastal" => w(0.39, 0.08, 3.5, 0.000_25, 0.000_9, 220.0, 1350.0, 1620.0, 1.0, 9.0),
        "mist" => w(0.22, 0.25, 6.0, 0.006, 0.004, 45.0, 1150.0, 980.0, 0.95, 5.5),
        "overcast" => w(0.85, 0.88, 8.0, 0.000_5, 0.000_7, 260.0, 770.0, 1280.0, 0.8, 9.8),
        "rain" => w(0.98, 0.97, 9.5, 0.002_4, 0.000_7, 300.0, 640.0, 1450.0, 0.55, 11.7),
        "golden_hour" => w(0.3, 0.0, 4.5, 0.000_45, 0.0, 180.0, 1500.0, 1300.0, 1.0, 6.0),
        "night" => w(0.12, 0.0, 2.5, 0.000_15, 0.0, 200.0, 1700.0, 900.0, 1.0, 5.0),
        _ => w(0.14, 0.0, 2.5, 0.000_12, 0.000_5, 200.0, 1680.0, 970.0, 1.0, 7.2),
    }
}

/// The whole environment for a preset at a place and time.
fn preset(name: &str, latitude: f32, longitude: f32, day: f32, hour: f32, utc_offset: f32, seed: u32) -> Environment {
    let w = weather(name);
    let (mut azimuth, mut elevation) = sun_position(latitude, longitude, day, hour, utc_offset);
    match name {
        "golden_hour" => {
            // The evening moment the sun stands 7 degrees up, whatever the hour.
            let low = (0..=96)
                .map(|i| 12.0 + i as f32 / 8.0)
                .map(|h| sun_position(latitude, longitude, day, h, utc_offset))
                .find(|(_, e)| *e <= 7.0);
            (azimuth, elevation) = low.map_or((270.0, 7.0), |(a, _)| (a, 7.0));
        }
        "night" => {
            // The moon stands in for the sun: high, opposite, and faint.
            (azimuth, elevation) = ((azimuth + 180.0).rem_euclid(360.0), 42.0);
        }
        _ => {}
    }
    let night = name == "night";
    let above = smoothstep(-3.0, 3.0, elevation);
    let haze = w.turbidity / 2.5;
    let sun = if night {
        Sun {
            azimuth,
            elevation,
            color: Vec3::new(0.62, 0.74, 1.0),
            intensity: 0.02,
            size: 0.52,
        }
    } else {
        Sun {
            azimuth,
            elevation,
            // White: the renderer's atmosphere reddens the sun as it sinks, and the sky with
            // it. Tinting it here as well would do it twice and turn the whole sky amber.
            color: Vec3::ONE,
            intensity: (1.0 - w.deck) * above,
            // Broken clouds leave the direct solar core nearly intact.
            // Its broad halo dominates only under a continuous deck.
            size: lerp(0.53, 12.0, smoothstep(0.04, 0.92, w.deck.min(w.cloud))),
        }
    };
    let dawn = if hour < 12.0 {
        1.0 - smoothstep(6.0, 9.5, hour)
    } else {
        0.0
    };
    // Fog takes the colour of the light it scatters.
    let daylight = if night { 0.0 } else { above };
    let fog_color = Vec3::new(0.012, 0.016, 0.028).lerp(
        Vec3::new(0.80, 0.84, 0.88).lerp(
            if night { sun.color } else { sunlight(elevation, haze) },
            0.35 * (1.0 - w.deck),
        ) * lerp(0.55, 1.0, 1.0 - w.deck),
        daylight,
    );
    Environment {
        sun,
        sky: if night {
            Sky::Gradient {
                zenith: Vec3::new(0.001_5, 0.003, 0.009),
                horizon: Vec3::new(0.005, 0.008, 0.016),
                ground: Vec3::new(0.001, 0.001_5, 0.002),
            }
        } else {
            Sky::Physical {
                turbidity: w.turbidity,
                ground: Vec3::new(0.16, 0.19, 0.12),
            }
        },
        sky_intensity: w.sky,
        fog: Fog {
            density: w.fog + w.morning * dawn,
            base: 0.0,
            falloff: w.fog_falloff,
            color: fog_color,
        },
        clouds: Clouds {
            coverage: w.cloud,
            base: w.cloud_base,
            top: w.cloud_base + w.cloud_depth,
            density: lerp(0.6, 1.6, w.deck),
            // The prevailing wind of the legacy worlds: towards the south-east.
            wind: Vec2::new(0.8, 0.6) * w.wind,
            seed,
        },
        exposure: 0.0,
    }
}

fn place_and_time(def: NodeDef) -> NodeDef {
    def.param(
        ParamDef::float("hour", 12.0)
            .range(0.0, 24.0)
            .doc("Local clock time in hours: 7.5 is half past seven in the morning."),
    )
    .param(
        ParamDef::float("latitude", -28.8)
            .range(-90.0, 90.0)
            .doc("Degrees north of the equator; south is negative."),
    )
    .param(
        ParamDef::float("longitude", 153.5)
            .range(-180.0, 180.0)
            .doc("Degrees east of Greenwich; west is negative."),
    )
    .param(
        ParamDef::int("month", 12)
            .range(1.0, 12.0)
            .doc("Month of the year, 1 to 12."),
    )
    .param(ParamDef::int("day", 28).range(1.0, 31.0).doc("Day of the month."))
    .param(
        ParamDef::float("utc_offset", 11.0)
            .range(-12.0, 14.0)
            .doc("Hours the local clock is ahead of UTC, with daylight saving: 11 for Sydney in summer."),
    )
}

fn time_of(c: &Cook) -> (f32, f32, f32, f32, f32) {
    (
        c.f32("latitude"),
        c.f32("longitude"),
        day_of_year(c.i32("month"), c.i32("day")),
        c.f32("hour"),
        c.f32("utc_offset"),
    )
}

pub(super) fn register(registry: &mut Registry) {
    registry.add(
        place_and_time(
            NodeDef::new(
                "scene_environment",
                "scene",
                "Sets the whole sky from a weather preset and a time: the sun where it stands at that place, date and hour, its colour and strength, the haze, fog and cloud. `golden_hour` and `night` choose their own light whatever the hour.",
            )
            .optional_input("scene", ValueType::Scene)
            .output(ValueType::Scene)
            .param(ParamDef::choice("weather", &WEATHERS).doc(
                "`clear`, `coastal` (scattered cloud), `mist` (valley fog, thickest at dawn), `overcast`, `rain` (a dark low deck), `golden_hour` (low evening sun) or `night` (moonlight).",
            )),
        )
        .param(ParamDef::float("sun_scale", 1.0).range(0.0, 4.0).doc("Multiplies the strength of the sun the preset chose."))
        .param(ParamDef::float("fog_scale", 1.0).range(0.0, 10.0).doc("Multiplies the fog the preset chose."))
        .param(ParamDef::float("cloud_scale", 1.0).range(0.0, 4.0).doc("Scales the preset's cloud cover without changing the cloud base, depth or wind."))
        .param(ParamDef::float("exposure", 0.0).range(-5.0, 5.0).doc("Stops of exposure."))
        .param(ParamDef::int("seed", 0).doc("Changes the pattern of the clouds."))
        .cook(|c| {
            let mut scene = base_scene(c)?;
            let (latitude, longitude, day, hour, offset) = time_of(c);
            let mut environment = preset(c.str("weather"), latitude, longitude, day, hour, offset, c.seed("seed"));
            environment.sun.intensity *= c.f32("sun_scale");
            environment.fog.density *= c.f32("fog_scale");
            environment.clouds.coverage = (environment.clouds.coverage * c.f32("cloud_scale")).clamp(0.0, 1.0);
            environment.exposure = c.f32("exposure");
            scene.environment = environment;
            Ok(scene.into())
        }),
    );
    registry.add(
        place_and_time(
            NodeDef::new(
                "scene_sun",
                "scene",
                "Puts the sun where it stands at a latitude, longitude, date and hour, and tints it for its height. Leaves the sky, fog and cloud as they are.",
            )
            .optional_input("scene", ValueType::Scene)
            .output(ValueType::Scene),
        )
        .param(ParamDef::float("intensity", 1.0).range(0.0, 4.0).doc("1 is direct sun on a clear day. It fades out as the sun sets."))
        .param(ParamDef::bool("tint", true).doc("Let the atmosphere colour the light: white overhead, amber near the horizon. Off keeps the scene's sun colour."))
        .param(ParamDef::float("size", 0.53).range(0.1, 30.0).doc("Angular diameter in degrees: larger gives softer shadows."))
        .cook(|c| {
            let mut scene = base_scene(c)?;
            let (latitude, longitude, day, hour, offset) = time_of(c);
            let (azimuth, elevation) = sun_position(latitude, longitude, day, hour, offset);
            let sun = &mut scene.environment.sun;
            (sun.azimuth, sun.elevation, sun.size) = (azimuth, elevation, c.f32("size"));
            sun.intensity = c.f32("intensity") * smoothstep(-3.0, 3.0, elevation);
            if c.bool("tint") {
                // The renderer's atmosphere reddens a white sun by its elevation.
                sun.color = Vec3::ONE;
            }
            Ok(scene.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "scene_fog",
            "scene",
            "Sets the height fog of a scene: thickest at `base`, thinning with height.",
        )
        .optional_input("scene", ValueType::Scene)
        .output(ValueType::Scene)
        .param(
            ParamDef::float("density", 0.002)
                .range(0.0, 0.1)
                .doc("Fog per metre at `base`: 0.002 hides things about a kilometre away, 0.02 at a hundred metres."),
        )
        .param(ParamDef::float("base", 0.0).doc("Height in metres where the fog is thickest: the valley floor."))
        .param(
            ParamDef::float("falloff", 200.0)
                .range(1.0, 5000.0)
                .doc("The fog halves every this many metres up. Low values make a ground mist."),
        )
        .param(ParamDef::color("color", [0.8, 0.84, 0.88]).doc("Colour of the fog in daylight."))
        .cook(|c| {
            let mut scene = base_scene(c)?;
            scene.environment.fog = Fog {
                density: c.f32("density"),
                base: c.f32("base"),
                falloff: c.f32("falloff").max(0.01),
                color: c.vec3("color"),
            };
            Ok(scene.into())
        }),
    );
    registry.add(
        NodeDef::new("scene_clouds", "scene", "Sets the procedural cloud layer of a scene.")
            .optional_input("scene", ValueType::Scene)
            .output(ValueType::Scene)
            .param(
                ParamDef::float("coverage", 0.4)
                    .range(0.0, 1.0)
                    .doc("Fraction of the sky covered. 0 removes the layer."),
            )
            .param(
                ParamDef::float("base", 1200.0)
                    .range(0.0, 10000.0)
                    .doc("Height of the cloud base in metres."),
            )
            .param(
                ParamDef::float("depth", 1000.0)
                    .range(10.0, 8000.0)
                    .doc("Thickness of the layer in metres."),
            )
            .param(
                ParamDef::float("density", 1.0)
                    .range(0.0, 4.0)
                    .doc("How opaque the clouds are."),
            )
            .param(
                ParamDef::float("wind_bearing", 127.0)
                    .range(0.0, 360.0)
                    .doc("Compass bearing the clouds drift towards, in degrees."),
            )
            .param(
                ParamDef::float("wind_speed", 4.0)
                    .range(0.0, 60.0)
                    .doc("Drift in metres per second."),
            )
            .param(ParamDef::int("seed", 0).doc("Changes the pattern."))
            .cook(|c| {
                let mut scene = base_scene(c)?;
                let bearing = c.f32("wind_bearing").to_radians();
                scene.environment.clouds = Clouds {
                    coverage: c.f32("coverage").clamp(0.0, 1.0),
                    base: c.f32("base"),
                    top: c.f32("base") + c.f32("depth").max(0.0),
                    density: c.f32("density"),
                    wind: Vec2::new(sin(bearing), -cos(bearing)) * c.f32("wind_speed"),
                    seed: c.seed("seed"),
                };
                Ok(scene.into())
            }),
    );
}

/// The environment of a scene value, for tests.
#[cfg(test)]
fn environment_of(value: wurld_graph::Value) -> (std::sync::Arc<wurld_core::Scene>, Environment) {
    let wurld_graph::Value::Scene(scene) = value else {
        panic!("expected a scene")
    };
    let environment = scene.environment;
    (scene, environment)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::cook;

    #[test]
    fn sun_position_matches_the_almanac() {
        // Teven, 28 December, daylight time. Sunrise is about 5:50, noon about 12:50.
        let at = |hour: f32| sun_position(-28.806, 153.484, day_of_year(12, 28), hour, 11.0);
        let (azimuth, elevation) = at(7.3);
        assert!(
            (elevation - 17.5).abs() < 1.5 && (azimuth - 107.0).abs() < 2.0,
            "{azimuth} {elevation}"
        );
        let (azimuth, elevation) = at(12.8);
        assert!(
            elevation > 83.0 && !(20.0..340.0).contains(&azimuth),
            "noon sun is high and due north: {azimuth} {elevation}"
        );
        assert!(at(5.6).1 < 0.0 && at(6.1).1 > 0.0, "sunrise");
        assert!(at(19.5).1 > 0.0 && at(20.1).1 < 0.0, "sunset");
        assert!(
            (at(18.0).0 - 250.0).abs() < 5.0,
            "the evening sun is west-south-west: {}",
            at(18.0).0
        );
        // London at the June solstice: noon sun due south, 62 degrees up.
        let (azimuth, elevation) = sun_position(51.5, -0.1, day_of_year(6, 21), 13.0, 1.0);
        assert!(
            (azimuth - 180.0).abs() < 2.0 && (elevation - 61.9).abs() < 1.0,
            "{azimuth} {elevation}"
        );
        assert_eq!(
            (day_of_year(1, 1), day_of_year(3, 1), day_of_year(12, 31)),
            (1.0, 60.0, 365.0)
        );
    }

    #[test]
    fn sunlight_reddens_towards_the_horizon() {
        let (high, low) = (sunlight(70.0, 1.0), sunlight(3.0, 1.0));
        assert!(high.x > 0.95 && high.z > 0.85, "{high}");
        assert!(low.x > low.y && low.y > low.z && low.z < 0.35 * low.x, "{low}");
        assert!(sunlight(3.0, 3.0).length() < low.length(), "haze dims it");
    }

    #[test]
    fn presets_set_the_whole_sky() {
        let sky = |params: &str| {
            environment_of(cook(&format!(
                r#"{{ "out": {{ "type": "scene_environment", "params": {{ {params} }} }} }}"#
            )))
            .1
        };
        let clear = sky(r#""weather": "clear", "hour": 10"#);
        assert!(clear.sun.intensity > 0.99 && clear.sun.elevation > 40.0);
        assert!(clear.clouds.coverage < 0.2 && clear.fog.density < 0.000_5);
        let sparse = sky(r#""weather": "clear", "hour": 10, "cloud_scale": 0.5"#);
        assert_eq!(sparse.clouds.coverage, clear.clouds.coverage * 0.5);
        assert_eq!(sparse.clouds.base, clear.clouds.base);
        assert_eq!(sky(r#""weather": "rain", "cloud_scale": 2"#).clouds.coverage, 1.0);
        let overcast = sky(r#""weather": "overcast", "hour": 10"#);
        assert!(overcast.sun.intensity < 0.2 && overcast.clouds.coverage > 0.8 && overcast.sun.size > 5.0);
        assert!(overcast.clouds.top > overcast.clouds.base);
        let rain = sky(r#""weather": "rain", "hour": 10"#);
        assert!(rain.sun.intensity < overcast.sun.intensity && rain.sky_intensity < overcast.sky_intensity);
        assert!(rain.fog.density > overcast.fog.density);
        let mist = |hour: f32| sky(&format!(r#""weather": "mist", "hour": {hour}"#)).fog;
        assert!(mist(6.5).density > mist(11.0).density && mist(11.0).density > 20.0 * clear.fog.density);
        assert!(mist(11.0).falloff < 100.0, "mist hugs the ground");
        assert_eq!(
            sky(r#""weather": "coastal", "hour": 10"#).sun.azimuth,
            clear.sun.azimuth
        );

        // Golden hour and night choose their own light.
        let golden = sky(r#""weather": "golden_hour", "hour": 3"#);
        assert_eq!(golden.sun.elevation, 7.0);
        assert!(
            (golden.sun.azimuth - 245.0).abs() < 10.0,
            "evening, in the west: {}",
            golden.sun.azimuth
        );
        assert!(golden.sun.color == Vec3::ONE && golden.sun.intensity > 0.9);
        let night = sky(r#""weather": "night", "hour": 12"#);
        assert!(night.sun.intensity < 0.05 && night.sun.elevation > 0.0 && night.sun.color.z > night.sun.color.x);
        assert!(matches!(night.sky, Sky::Gradient { .. }));
        // A clear day after sunset has no sun.
        assert_eq!(sky(r#""weather": "clear", "hour": 23"#).sun.intensity, 0.0);
        let scaled = sky(r#""weather": "clear", "hour": 10, "sun_scale": 0.5, "fog_scale": 2, "exposure": 1"#);
        assert!((scaled.sun.intensity - 0.5 * clear.sun.intensity).abs() < 1e-6);
        assert_eq!((scaled.fog.density, scaled.exposure), (2.0 * clear.fog.density, 1.0));
    }

    #[test]
    fn sun_fog_and_clouds_change_only_their_part() {
        let (scene, environment) = environment_of(cook(
            r#"{ "box": { "type": "box" },
                 "start": { "type": "scene_output", "inputs": { "geometry": "box" }, "params": { "turbidity": 7 } },
                 "sun": { "type": "scene_sun", "inputs": { "scene": "start" }, "params": { "hour": 18.5, "latitude": 40, "longitude": 0, "month": 6, "day": 21, "utc_offset": 0 } },
                 "fog": { "type": "scene_fog", "inputs": { "scene": "sun" }, "params": { "density": 0.01, "base": 30, "falloff": 50 } },
                 "out": { "type": "scene_clouds", "inputs": { "scene": "fog" }, "params": { "coverage": 0.6, "base": 900, "depth": 500, "wind_bearing": 90, "wind_speed": 5 } } }"#,
        ));
        assert_eq!(scene.root.instances.len(), 1, "the geometry is kept");
        assert!(scene.camera("main").is_some());
        assert!(matches!(environment.sky, Sky::Physical { turbidity, .. } if turbidity == 7.0));
        let sun = environment.sun;
        assert!(
            sun.elevation > 5.0 && sun.elevation < 20.0 && (sun.azimuth - 290.0).abs() < 8.0,
            "{sun:?}"
        );
        assert_eq!(sun.color, Vec3::ONE, "the renderer reddens it");
        assert_eq!(
            (environment.fog.density, environment.fog.base, environment.fog.falloff),
            (0.01, 30.0, 50.0)
        );
        assert_eq!((environment.clouds.coverage, environment.clouds.top), (0.6, 1400.0));
        assert!((environment.clouds.wind - Vec2::new(5.0, 0.0)).length() < 1e-4);
    }
}
