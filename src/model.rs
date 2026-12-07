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
    /// Targeting rules, checked in order after overrides and before the strategy. First match wins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
}
/// Matches when every non-empty list contains the caller's attribute (AND across lists, OR within one).
/// A caller that does not send an attribute a rule tests never matches that rule.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rule {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// ISO 3166-1 alpha-2, e.g. "US".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub countries: Vec<String>,
    /// Names of country groups (built-in such as "EU" or "NA", or custom). Counts as listing all their countries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub country_groups: Vec<String>,
    /// Opaque sub-country or provider region identifier, e.g. "US-CA" or "asia-south1". Aliases of a
    /// registered region (Mumbai, BOM, ...) match the same callers as the region itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<String>,
    /// Plan names as your service sends them, e.g. "free", "pro". Exact match.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plans: Vec<String>,
    /// Names of segments in the flag's namespace. Matches when the subject is in any of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub segments: Vec<String>,
    /// true = serve when the attributes do NOT match (e.g. everyone outside the EU).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub negate: bool,
    /// Serve this variant, split matching subjects by `buckets` (needs subject_id), or run any `strategy`
    /// for them (static, percentage, phased, rotation, scheduled, window). Exactly one of the three.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buckets: Option<Vec<Bucket>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strategy: Option<Strategy>,
}
/// A named, reusable group of subjects, stored per namespace. Same lists and matching as a rule.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Segment {
    #[serde(default)]
    pub countries: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub country_groups: Vec<String>,
    #[serde(default)]
    pub regions: Vec<String>,
    #[serde(default)]
    pub plans: Vec<String>,
    /// Nested segments (same namespace). With any listed, the subject must be in at least one of them as well.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub segments: Vec<String>,
    /// true = the subject is in this segment when it does NOT match the lists and nested segments above.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub negate: bool,
}
pub type Segments = std::collections::HashMap<String, Segment>;
/// Longest chain of segments that may nest: a rule's segment, its nested one, and so on.
pub const MAX_SEGMENT_CHAIN: usize = 5;
/// Rejects loops, unknown names and chains longer than `MAX_SEGMENT_CHAIN` in a namespace's whole set of segments.
pub fn check_segment_graph(all: &Segments) -> Result<(), String> {
    fn walk(
        name: &str,
        all: &Segments,
        path: &mut Vec<String>,
        done: &mut std::collections::HashMap<String, usize>,
    ) -> Result<usize, String> {
        if let Some(d) = done.get(name) {
            return Ok(*d);
        }
        if let Some(i) = path.iter().position(|p| p == name) {
            return Err(format!(
                "segments would loop: {} -> {name}",
                path[i..].join(" -> ")
            ));
        }
        path.push(name.to_string());
        let mut deepest = 0;
        for n in &all[name].segments {
            if !all.contains_key(n) {
                return Err(format!("segment '{name}' uses the unknown segment '{n}'"));
            }
            deepest = deepest.max(walk(n, all, path, done)?);
        }
        path.pop();
        let depth = deepest + 1;
        if depth > MAX_SEGMENT_CHAIN {
            return Err(format!(
                "segment '{name}' nests {depth} levels deep, at most {MAX_SEGMENT_CHAIN} are allowed"
            ));
        }
        done.insert(name.to_string(), depth);
        Ok(depth)
    }
    let (mut done, mut names) = (Default::default(), all.keys().collect::<Vec<_>>());
    names.sort(); // a stable error message
    for n in names {
        walk(n, all, &mut vec![], &mut done)?;
    }
    Ok(())
}
/// Format checks shared by rules and segments. `what` prefixes the error.
fn check_attrs(
    what: &str,
    c: &[String],
    g: &[String],
    r: &[String],
    p: &[String],
) -> Result<(), String> {
    if c.len() + r.len() + p.len() > 500 {
        return Err(format!("{what}: at most 500 values"));
    }
    if g.len() > 50 {
        return Err(format!("{what}: at most 50 country groups"));
    }
    if let Some(g) = g.iter().find(|g| !valid_group(g)) {
        return Err(format!(
            "{what}: invalid country group '{g}' (use 1-32 capital letters, digits, '-' or '_')"
        ));
    }
    if let Some(c) = c.iter().find(|c| !valid_country(c)) {
        return Err(format!(
            "{what}: '{c}' is not an ISO 3166-1 alpha-2 country code (e.g. US)"
        ));
    }
    if let Some(x) = r.iter().find(|x| !valid_region(x)) {
        return Err(format!(
            "{what}: invalid region '{x}' (use 1-64 letters, digits, '-', '_' or '.')"
        ));
    }
    if let Some(p) = p.iter().find(|p| !valid_plan(p)) {
        return Err(format!("{what}: invalid plan name '{p}'"));
    }
    Ok(())
}
impl Segment {
    pub fn validate(&self) -> Result<(), String> {
        if self.countries.is_empty()
            && self.country_groups.is_empty()
            && self.regions.is_empty()
            && self.plans.is_empty()
            && self.segments.is_empty()
        {
            return Err(
                "a segment needs at least one country, country group, region, plan or nested segment".into(),
            );
        }
        if self.segments.len() > 20 {
            return Err("segment: at most 20 nested segments".into());
        }
        if let Some(n) = self.segments.iter().find(|n| !valid_name(n)) {
            return Err(format!("segment: invalid nested segment name '{n}'"));
        }
        check_attrs(
            "segment",
            &self.countries,
            &self.country_groups,
            &self.regions,
            &self.plans,
        )
    }
}
pub fn valid_country(s: &str) -> bool {
    s.len() == 2 && s.bytes().all(|b| b.is_ascii_uppercase())
}
/// Opaque sub-country or provider region identifier, e.g. `US-CA`, `asia-south1` or `Asia/Mumbai`.
pub fn valid_region(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'))
}
/// Country group names, built-in or custom: capital letters, digits, `-` and `_`.
pub fn valid_group(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}
pub fn valid_plan(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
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

/// Checks one strategy against the flag's variants. `has` says whether a variant key exists.
fn check_strategy(strategy: &Strategy, has: &dyn Fn(&str) -> bool) -> Result<(), String> {
    let need = |v: &str, what: &str| -> Result<(), String> {
        if has(v) {
            Ok(())
        } else {
            Err(format!("{what}: unknown variant '{v}'"))
        }
    };
    match strategy {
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
        if self.rules.len() > 100 {
            return Err("rules: at most 100".into());
        }
        for (i, r) in self.rules.iter().enumerate() {
            let what = format!("rule {}", i + 1);
            if r.countries.is_empty()
                && r.country_groups.is_empty()
                && r.regions.is_empty()
                && r.plans.is_empty()
                && r.segments.is_empty()
            {
                return Err(format!(
                    "{what}: needs at least one country, country group, region, plan or segment"
                ));
            }
            check_attrs(&what, &r.countries, &r.country_groups, &r.regions, &r.plans)?;
            if r.segments.len() > 20 {
                return Err(format!("{what}: at most 20 segments"));
            }
            if let Some(n) = r.segments.iter().find(|n| !valid_name(n)) {
                return Err(format!("{what}: invalid segment name '{n}'"));
            }
            match (&r.variant, &r.buckets, &r.strategy) {
                (Some(v), None, None) => need(v, &what)?,
                (None, Some(b), None) => check_buckets(b, &has, &what)?,
                (None, None, Some(st)) => {
                    check_strategy(st, &has).map_err(|e| format!("{what}: {e}"))?
                }
                _ => {
                    return Err(format!(
                        "{what}: set exactly one of variant, buckets or strategy"
                    ));
                }
            }
        }
        check_strategy(&self.strategy, &has)?;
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

#[cfg(test)]
mod rule_tests {
    use super::*;

    #[test]
    fn rules_are_validated() {
        let flag = Flag {
            namespace: "default".into(),
            key: "f".into(),
            kind: Kind::Boolean,
            description: String::new(),
            variants: boolean_variants(),
            icon: None,
        };
        let check = |r: serde_json::Value| {
            serde_json::from_value::<EnvConfig>(json!({
                "strategy": { "type": "static", "variant": "false" },
                "rules": [r],
            }))
            .unwrap()
            .validate(&flag)
        };
        assert!(check(json!({ "countries": ["US"], "regions": ["US-CA", "asia-south1"], "plans": ["pro"], "variant": "true" })).is_ok());
        assert!(
            check(json!({ "plans": ["pro"], "buckets": [{ "variant": "true", "weight": 100 }] }))
                .is_ok()
        );
        let sched = json!({ "type": "scheduled", "default": "false", "changes": [] });
        assert!(check(json!({ "country_groups": ["EU"], "strategy": sched })).is_ok());
        assert!(
            check(json!({ "plans": ["pro"], "strategy": { "type": "static", "variant": "true" } }))
                .is_ok()
        );
        for bad in [
            json!({ "plans": ["pro"], "strategy": { "type": "static", "variant": "maybe" } }),
            json!({ "plans": ["pro"], "variant": "true", "strategy": sched }),
            json!({ "country_groups": ["eu"], "variant": "true" }), // lowercase group
            json!({ "variant": "true" }),                           // matches nothing specific
            json!({ "countries": ["us"], "variant": "true" }),      // lowercase
            json!({ "plans": ["pro plan"], "variant": "true" }),    // space
            json!({ "plans": ["pro"] }),                            // serves nothing
            json!({ "plans": ["pro"], "variant": "maybe" }),        // unknown variant
            json!({ "plans": ["pro"], "variant": "true", "buckets": [{ "variant": "true", "weight": 100 }] }),
        ] {
            assert!(check(bad.clone()).is_err(), "{bad}");
        }
    }
}

#[cfg(test)]
mod segment_graph_tests {
    use super::*;

    fn graph(edges: &[(&str, &[&str])]) -> Segments {
        edges
            .iter()
            .map(|(n, nested)| {
                (
                    n.to_string(),
                    Segment {
                        countries: vec!["US".into()],
                        segments: nested.iter().map(|x| x.to_string()).collect(),
                        ..Default::default()
                    },
                )
            })
            .collect()
    }

    #[test]
    fn loops_unknown_names_and_depth_are_refused() {
        assert!(
            check_segment_graph(&graph(&[("a", &["b", "c"]), ("b", &["c"]), ("c", &[])])).is_ok()
        );
        let e = check_segment_graph(&graph(&[("a", &["b"]), ("b", &["a"])])).unwrap_err();
        assert!(e.contains("loop") && e.contains("a -> b -> a"), "{e}");
        assert!(check_segment_graph(&graph(&[("a", &["a"])])).is_err());
        assert!(
            check_segment_graph(&graph(&[("a", &["gone"])]))
                .unwrap_err()
                .contains("gone")
        );
        // a chain of MAX_SEGMENT_CHAIN is fine, one more is not
        let chain = |n: usize| {
            let names: Vec<String> = (0..n).map(|i| format!("s{i}")).collect();
            let edges: Vec<(&str, Vec<&str>)> = names
                .iter()
                .enumerate()
                .map(|(i, x)| {
                    (
                        x.as_str(),
                        names
                            .get(i + 1)
                            .map(|y| vec![y.as_str()])
                            .unwrap_or_default(),
                    )
                })
                .collect();
            graph(
                &edges
                    .iter()
                    .map(|(a, b)| (*a, b.as_slice()))
                    .collect::<Vec<_>>(),
            )
        };
        assert!(check_segment_graph(&chain(MAX_SEGMENT_CHAIN)).is_ok());
        assert!(check_segment_graph(&chain(MAX_SEGMENT_CHAIN + 1)).is_err());
    }

    #[test]
    fn a_segment_may_consist_only_of_nested_ones() {
        let only = Segment {
            segments: vec!["x".into()],
            ..Default::default()
        };
        assert!(only.validate().is_ok());
        assert!(
            Segment {
                negate: true,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            Segment {
                segments: vec!["Bad Name".into()],
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }
}
