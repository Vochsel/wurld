//! What stages cost, learnt from running them, for `--dry-run` estimates.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The measured cost of one kind of work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cost {
    /// Seconds per unit (a frame, a shot, a second of sound), averaged over runs.
    pub per_unit: f64,
    /// Seconds and units of the latest run.
    pub seconds: f64,
    pub units: f64,
    pub runs: u32,
}

/// `costs.json`: costs by name, such as `render/draft/teven` or `sound/draft`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Costs(pub BTreeMap<String, Cost>);

/// An estimate, and whether it rests on a measurement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub seconds: f64,
    pub measured: bool,
}

impl Costs {
    pub fn load(path: &Path) -> Self {
        crate::read_json(path).unwrap_or_default()
    }

    /// Records a run. New measurements count for half, so one odd run (a
    /// busy machine) does not throw the estimate far.
    pub fn record(&mut self, name: &str, seconds: f64, units: f64) {
        if units <= 0.0 || seconds < 0.0 {
            return;
        }
        let now = seconds / units;
        let cost = self.0.entry(name.to_owned()).or_default();
        cost.per_unit = if cost.runs == 0 {
            now
        } else {
            cost.per_unit * 0.5 + now * 0.5
        };
        (cost.seconds, cost.units) = (seconds, units);
        cost.runs += 1;
    }

    /// The cost of `units` of `name`. Without a measurement of `name`, the
    /// mean of measurements whose name starts with `family` is used, and
    /// failing that `guess` seconds per unit.
    pub fn estimate(&self, name: &str, family: &str, units: f64, guess: f64) -> Estimate {
        if let Some(cost) = self.0.get(name).filter(|c| c.runs > 0) {
            return Estimate {
                seconds: cost.per_unit * units,
                measured: true,
            };
        }
        let kin: Vec<f64> = self
            .0
            .iter()
            .filter(|(key, cost)| key.starts_with(family) && cost.runs > 0)
            .map(|(_, cost)| cost.per_unit)
            .collect();
        if kin.is_empty() {
            Estimate {
                seconds: guess * units,
                measured: false,
            }
        } else {
            Estimate {
                seconds: kin.iter().sum::<f64>() / kin.len() as f64 * units,
                measured: true,
            }
        }
    }
}

/// `75` as `1 min 15 s`.
pub fn human(seconds: f64) -> String {
    if seconds < 0.95 {
        format!("{:.1} s", seconds)
    } else if seconds < 90.0 {
        format!("{:.0} s", seconds)
    } else if seconds < 5400.0 {
        format!("{} min {:02} s", (seconds / 60.0) as u64, (seconds % 60.0) as u64)
    } else {
        format!(
            "{} h {:02} min",
            (seconds / 3600.0) as u64,
            ((seconds % 3600.0) / 60.0) as u64
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn costs_are_learnt_and_fall_back_to_kin_then_guesses() {
        let mut costs = Costs::default();
        let guess = costs.estimate("render/draft/teven", "render/draft/", 10.0, 2.0);
        assert_eq!((guess.seconds, guess.measured), (20.0, false));
        costs.record("render/draft/fernwater", 50.0, 10.0);
        let kin = costs.estimate("render/draft/teven", "render/draft/", 10.0, 2.0);
        assert_eq!((kin.seconds, kin.measured), (50.0, true));
        costs.record("render/draft/teven", 30.0, 10.0);
        costs.record("render/draft/teven", 10.0, 10.0);
        assert_eq!(
            costs.estimate("render/draft/teven", "render/draft/", 4.0, 2.0).seconds,
            8.0
        );
        costs.record("nothing", 5.0, 0.0);
        assert!(!costs.0.contains_key("nothing"));
        assert_eq!(
            (human(0.4), human(75.0), human(600.0), human(7260.0)),
            ("0.4 s".into(), "75 s".into(), "10 min 00 s".into(), "2 h 01 min".into())
        );
    }
}
