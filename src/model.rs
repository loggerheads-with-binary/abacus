use chrono::{DateTime, NaiveTime, Utc, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Variant {
    pub key: String,
    pub value: Value,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Boolean,
    Multivariate,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Flag {
    pub namespace: String,
    pub key: String,
    pub kind: Kind,
    pub description: String,
    pub variants: Vec<Variant>,
    /// Tabler icon name chosen by the user; None = default for the kind.
    #[serde(default)]
    pub icon: Option<String>,
}

pub fn boolean_variants() -> Vec<Variant> {
    vec![
        Variant {
            key: "true".into(),
            value: json!(true),
        },
        Variant {
            key: "false".into(),
            value: json!(false),
        },
    ]
}

/// Names for namespaces, environments and flag keys.
pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
        })
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Bucket {
    pub variant: String,
    /// Percent of subjects, 0..=100. All buckets of a strategy must sum to 100.
    pub weight: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Weighted {
    pub variant: String,
    #[serde(default = "one")]
    pub weight: f64,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Stickiness {
    /// Same subject_id always lands in the same bucket.
    #[default]
    Id,
    /// Fresh random draw on every call; subject_id not needed.
    Random,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Ramp {
    /// Weights jump when the next phase starts.
    #[default]
    Step,
    /// Weights interpolate linearly between consecutive phases.
    Linear,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum After {
    /// Attempts beyond the sequence return a (weighted) random variant.
    #[default]
    Random,
    Cycle,
    First,
    Last,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Phase {
    pub at: DateTime<Utc>,
    pub buckets: Vec<Bucket>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Change {
    pub at: DateTime<Utc>,
    pub variant: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Strategy {
    /// Always one variant.
    Static { variant: String },
    /// Fixed percentage buckets.
    Percentage {
        #[serde(default)]
        stickiness: Stickiness,
        buckets: Vec<Bucket>,
    },
    /// Percentage buckets that change over time (phased rollouts).
    Phased {
        #[serde(default)]
        stickiness: Stickiness,
        #[serde(default)]
        ramp: Ramp,
        steps: Vec<Phase>,
    },
    /// Per-subject variant order; attempt N returns the Nth variant of that order.
    Rotation {
        variants: Vec<Weighted>,
        #[serde(default)]
        after: After,
    },
    /// One variant, switched at timestamps. No subject_id needed.
    Scheduled {
        default: String,
        changes: Vec<Change>,
    },
    /// `variant` inside a daily window, `default` outside it. Times are wall-clock in `timezone` (IANA name,
    /// e.g. "Asia/Kolkata"); `from` is inclusive, `to` exclusive, and `from` after `to` wraps midnight.
    /// `days` limits the window to weekdays (empty = every day); for a wrapping window, the day it starts on.
    Window {
        variant: String,
        default: String,
        from: NaiveTime,
        to: NaiveTime,
        #[serde(default = "utc_zone")]
        timezone: String,
        #[serde(default)]
        days: Vec<Weekday>,
    },
}

fn utc_zone() -> String {
    "UTC".into()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EnvConfig {
    /// Kill switch: false serves `off_variant` regardless of strategy.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Served when disabled or before a phased rollout starts. Defaults to "false" on boolean flags.
    #[serde(default)]
    pub off_variant: Option<String>,
    /// Hash salt. Change it to reshuffle everyone. Defaults to "<namespace>/<flag>".
    #[serde(default)]
    pub salt: Option<String>,
    pub strategy: Strategy,
    /// subject_id -> variant, checked before the strategy.
    #[serde(default)]
    pub overrides: BTreeMap<String, String>,
}

fn one() -> f64 {
    1.0
}
fn yes() -> bool {
    true
}

fn check_buckets(b: &[Bucket], has: &dyn Fn(&str) -> bool, what: &str) -> Result<(), String> {
    if b.is_empty() {
        return Err(format!("{what}: buckets must not be empty"));
    }
    let (mut seen, mut sum) = (HashSet::new(), 0.0);
    for x in b {
        if !has(&x.variant) {
            return Err(format!("{what}: unknown variant '{}'", x.variant));
        }
        if !seen.insert(&x.variant) {
            return Err(format!("{what}: duplicate variant '{}'", x.variant));
        }
        if x.weight.is_nan() || x.weight < 0.0 {
            return Err(format!("{what}: weight must be >= 0"));
        }
        sum += x.weight;
    }
    if (sum - 100.0).abs() > 0.01 {
        return Err(format!("{what}: weights sum to {sum}, expected 100"));
    }
    Ok(())
}

impl EnvConfig {
    pub fn validate(&self, flag: &Flag) -> Result<(), String> {
        let has = |v: &str| flag.variants.iter().any(|x| x.key == v);
        let need = |v: &str, what: &str| -> Result<(), String> {
            if has(v) {
                Ok(())
            } else {
                Err(format!("{what}: unknown variant '{v}'"))
            }
        };
        match (&self.off_variant, flag.kind) {
            (Some(v), _) => need(v, "off_variant")?,
            (None, Kind::Multivariate) => {
                return Err("off_variant is required for multivariate flags".into());
            }
            (None, Kind::Boolean) => {}
        }
        for (id, v) in &self.overrides {
            need(v, &format!("override for '{id}'"))?;
        }
        match &self.strategy {
            Strategy::Static { variant } => need(variant, "static")?,
            Strategy::Percentage { buckets, .. } => check_buckets(buckets, &has, "percentage")?,
            Strategy::Phased { steps, .. } => {
                if steps.is_empty() {
                    return Err("phased: steps must not be empty".into());
                }
                if steps.windows(2).any(|w| w[0].at >= w[1].at) {
                    return Err("phased: step times must be strictly ascending".into());
                }
                for s in steps {
                    check_buckets(&s.buckets, &has, "phased")?;
                }
            }
            Strategy::Rotation { variants, .. } => {
                if variants.is_empty() {
                    return Err("rotation: variants must not be empty".into());
                }
                let mut seen = HashSet::new();
                for w in variants {
                    need(&w.variant, "rotation")?;
                    if !seen.insert(&w.variant) {
                        return Err(format!("rotation: duplicate variant '{}'", w.variant));
                    }
                    if w.weight.is_nan() || w.weight <= 0.0 {
                        return Err("rotation: weight must be > 0".into());
                    }
                }
            }
            Strategy::Window {
                variant,
                default,
                from,
                to,
                timezone,
                ..
            } => {
                need(variant, "window")?;
                need(default, "window default")?;
                if from == to {
                    return Err("window: from and to must differ".into());
                }
                timezone
                    .parse::<chrono_tz::Tz>()
                    .map_err(|_| format!("window: unknown timezone '{timezone}'"))?;
            }
            Strategy::Scheduled { default, changes } => {
                need(default, "scheduled default")?;
                if changes.windows(2).any(|w| w[0].at >= w[1].at) {
                    return Err("scheduled: change times must be strictly ascending".into());
                }
                for c in changes {
                    need(&c.variant, "scheduled")?;
                }
            }
        }
        Ok(())
    }
}

/// Icon names are kebab-case identifiers; the UI ignores names it does not know.
pub fn valid_icon(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
#[cfg(test)]
mod icon_tests {
    #[test]
    fn icon_names_are_checked() {
        assert!(super::valid_icon("shopping-cart"));
        for bad in ["", "Rocket", "a b", &"x".repeat(33)] {
            assert!(!super::valid_icon(bad), "{bad}");
        }
    }
}
