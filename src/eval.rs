//! Pure evaluation: (config, subject, attempt, now) -> variant. No I/O.

use crate::model::*;
use chrono::{DateTime, Datelike, Utc};
use rand::Rng;
use sha2::{Digest, Sha256};
use std::fmt;

pub struct Ctx<'a> {
    pub subject_id: Option<&'a str>,
    pub attempt: Option<u32>,
    /// Normalized by `attributes`: "US", "US-CA", plan as sent.
    pub country: Option<&'a str>,
    pub region: Option<&'a str>,
    pub plan: Option<&'a str>,
    /// The namespace's segments that the config's rules refer to (see `referenced`).
    pub segments: &'a Segments,
    /// Region aliases and custom country groups. `region` above is already `geo.canon`ed.
    pub geo: &'a crate::geo::Geo,
}

#[derive(Debug)]
pub struct Outcome {
    pub variant: String,
    pub reason: &'static str,
    /// 0-based index of the targeting rule that matched.
    pub rule: Option<usize>,
}

/// (country, region, plan)
pub type Attributes = (Option<String>, Option<String>, Option<String>);

/// Normalizes caller-sent targeting attributes. Country and region are case-insensitive;
/// region is an opaque sub-country identifier, such as `US-CA` or `asia-south1`.
pub fn attributes(
    country: Option<&str>,
    region: Option<&str>,
    plan: Option<&str>,
) -> Result<Attributes, EvalError> {
    fn some(x: Option<&str>) -> Option<&str> {
        x.map(str::trim).filter(|x| !x.is_empty())
    }
    let country = some(country).map(str::to_ascii_uppercase);
    if let Some(c) = country.as_deref().filter(|c| !valid_country(c)) {
        return Err(EvalError::Invalid(format!(
            "country '{c}' is not an ISO 3166-1 alpha-2 code (e.g. US)"
        )));
    }
    let region = some(region).map(str::to_ascii_uppercase);
    if let Some(r) = region.as_deref().filter(|r| !valid_region(r)) {
        return Err(EvalError::Invalid(format!(
            "invalid region '{r}': use 1-64 letters, digits, '-', '_' or '.'"
        )));
    }
    let plan = some(plan).map(str::to_string);
    if let Some(p) = plan.as_deref().filter(|p| !valid_plan(p)) {
        return Err(EvalError::Invalid(format!("invalid plan name '{p}'")));
    }
    Ok((country, region, plan))
}

/// Every non-empty list must contain the subject's value; an empty list means "any". Countries and country
/// groups are one list. None = cannot tell, because a named country group does not exist.
fn attrs_match(c: &[String], g: &[String], r: &[String], p: &[String], ctx: &Ctx) -> Option<bool> {
    let plain = |list: &[String], v: Option<&str>| {
        list.is_empty() || v.is_some_and(|v| list.iter().any(|x| x == v))
    };
    let mut country = c.is_empty() && g.is_empty();
    if let Some(v) = ctx.country {
        country |= c.iter().any(|x| x == v);
        for n in g {
            country |= ctx.geo.in_group(n, v)?; // no short-circuit: a missing group anywhere fails the whole check
        }
    } else {
        for n in g {
            ctx.geo.in_group(n, "")?;
        }
    }
    let region = r.is_empty()
        || ctx
            .region
            .is_some_and(|v| r.iter().any(|x| ctx.geo.canon(x).eq_ignore_ascii_case(v)));
    Some(country && region && plain(p, ctx.plan))
}
/// Names of the segments a config's rules use, for loading before `evaluate`.
pub fn referenced(cfg: &EnvConfig) -> std::collections::BTreeSet<&str> {
    cfg.rules
        .iter()
        .flat_map(|r| r.segments.iter().map(String::as_str))
        .collect()
}

/// Whether the subject is in segment `name`. None = cannot tell: the segment (or one it nests) is missing, or the
/// nesting is too deep or loops. Callers treat that as "the rule does not match", never as a match.
fn in_segment(name: &str, ctx: &Ctx, depth: usize) -> Option<bool> {
    if depth >= MAX_SEGMENT_CHAIN {
        return None;
    }
    let s = ctx.segments.get(name)?;
    let mut nested = s.segments.is_empty();
    for n in &s.segments {
        nested |= in_segment(n, ctx, depth + 1)?; // no short-circuit: a missing one anywhere fails the whole check
    }
    let attrs = attrs_match(&s.countries, &s.country_groups, &s.regions, &s.plans, ctx)?;
    Some((nested && attrs) != s.negate)
}

fn matches(r: &Rule, ctx: &Ctx) -> bool {
    // An unresolvable segment never matches, even when the rule is negated: failing open would serve
    // "everyone not in <missing>".
    let mut in_any = r.segments.is_empty();
    for n in &r.segments {
        match in_segment(n, ctx, 0) {
            Some(b) => in_any |= b,
            None => return false,
        }
    }
    // a missing country group is treated like a missing segment: no match, never "everyone else"
    let Some(attrs) = attrs_match(&r.countries, &r.country_groups, &r.regions, &r.plans, ctx)
    else {
        return false;
    };
    (in_any && attrs) != r.negate
}

#[derive(Debug)]
pub enum EvalError {
    Missing(&'static str),
    Invalid(String),
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            EvalError::Missing(w) => write!(f, "'{w}' is required by this flag's strategy"),
            EvalError::Invalid(m) => write!(f, "{m}"),
        }
    }
}

/// Stable hash of (salt, parts) into [0, 1).
fn unit(salt: &str, parts: &[&str]) -> f64 {
    let mut h = Sha256::new();
    h.update(salt);
    for p in parts {
        h.update(b":");
        h.update(p);
    }
    let n = u64::from_be_bytes(h.finalize()[..8].try_into().unwrap());
    (n >> 11) as f64 / (1u64 << 53) as f64
}

/// Cumulative-range pick: variant i owns [sum(w[..i]), sum(w[..=i])). Growing the first
/// variants' weight therefore never moves a subject that is already inside them.
fn pick(w: &[(String, f64)], p: f64) -> String {
    let mut acc = 0.0;
    for (v, x) in w {
        acc += x;
        if p < acc {
            return v.clone();
        }
    }
    // float rounding: fall back to the last variant that can actually be chosen
    w.iter()
        .rev()
        .find(|(_, x)| *x > 0.0)
        .or(w.last())
        .map(|(v, _)| v.clone())
        .unwrap_or_default()
}

fn weights(b: &[Bucket]) -> Vec<(String, f64)> {
    b.iter().map(|x| (x.variant.clone(), x.weight)).collect()
}

fn blend(a: &Phase, b: &Phase, now: DateTime<Utc>) -> Vec<(String, f64)> {
    let span = (b.at - a.at).num_milliseconds().max(1) as f64;
    let f = ((now - a.at).num_milliseconds() as f64 / span).clamp(0.0, 1.0);
    let w = |p: &Phase, v: &str| {
        p.buckets
            .iter()
            .find(|x| x.variant == v)
            .map_or(0.0, |x| x.weight)
    };
    let mut names: Vec<&str> = a.buckets.iter().map(|x| x.variant.as_str()).collect();
    for x in &b.buckets {
        if !names.contains(&x.variant.as_str()) {
            names.push(&x.variant);
        }
    }
    names
        .into_iter()
        .map(|v| (v.to_string(), w(a, v) + (w(b, v) - w(a, v)) * f))
        .collect()
}

pub fn evaluate(
    ns: &str,
    key: &str,
    cfg: &EnvConfig,
    ctx: &Ctx,
    now: DateTime<Utc>,
) -> Result<Outcome, EvalError> {
    let out = |variant: String, reason: &'static str| -> Result<Outcome, EvalError> {
        Ok(Outcome {
            variant,
            reason,
            rule: None,
        })
    };
    let off = || cfg.off_variant.clone().unwrap_or_else(|| "false".into());
    if !cfg.enabled {
        return out(off(), "disabled");
    }
    let id = || ctx.subject_id.ok_or(EvalError::Missing("subject_id"));
    if let Some(v) = ctx.subject_id.and_then(|i| cfg.overrides.get(i)) {
        return out(v.clone(), "override");
    }
    let salt = cfg.salt.clone().unwrap_or_else(|| format!("{ns}/{key}"));
    let point = |s: &Stickiness| -> Result<f64, EvalError> {
        match s {
            Stickiness::Id => Ok(unit(&salt, &[id()?]) * 100.0),
            Stickiness::Random => Ok(rand::thread_rng().r#gen::<f64>() * 100.0),
        }
    };

    // the flag's own strategy, and the one a rule may carry instead of a fixed variant
    let run = |strategy: &Strategy| -> Result<Outcome, EvalError> {
        match strategy {
            Strategy::Static { variant } => out(variant.clone(), "static"),
            Strategy::Percentage {
                stickiness,
                buckets,
            } => out(pick(&weights(buckets), point(stickiness)?), "percentage"),
            Strategy::Phased {
                stickiness,
                ramp,
                steps,
            } => {
                let Some(i) = steps.iter().rposition(|s| s.at <= now) else {
                    return out(off(), "before_first_phase");
                };
                let w = match (ramp, steps.get(i + 1)) {
                    (Ramp::Linear, Some(next)) => blend(&steps[i], next, now),
                    _ => weights(&steps[i].buckets),
                };
                out(pick(&w, point(stickiness)?), "phased")
            }
            Strategy::Rotation { variants, after } => {
                let id = id()?;
                let attempt = ctx.attempt.ok_or(EvalError::Missing("attempt"))?;
                if attempt == 0 {
                    return Err(EvalError::Invalid("attempt starts at 1".into()));
                }
                // Weighted shuffle (Efraimidis-Spirakis), seeded by the subject: every subject sees
                // every variant once, in its own stable order; heavier variants tend to come earlier.
                let mut order: Vec<(f64, &Weighted)> = variants
                    .iter()
                    .map(|w| {
                        (
                            unit(&salt, &[id, &w.variant])
                                .max(f64::MIN_POSITIVE)
                                .powf(1.0 / w.weight),
                            w,
                        )
                    })
                    .collect();
                order.sort_by(|a, b| b.0.total_cmp(&a.0));
                let n = attempt as usize;
                if n <= order.len() {
                    return out(order[n - 1].1.variant.clone(), "rotation");
                }
                let v = match after {
                    After::Cycle => order[(n - 1) % order.len()].1.variant.clone(),
                    After::First => order[0].1.variant.clone(),
                    After::Last => order[order.len() - 1].1.variant.clone(),
                    After::Random => {
                        let total: f64 = variants.iter().map(|w| w.weight).sum();
                        let w: Vec<_> = variants
                            .iter()
                            .map(|w| (w.variant.clone(), w.weight))
                            .collect();
                        pick(&w, rand::thread_rng().r#gen::<f64>() * total)
                    }
                };
                out(v, "rotation_exhausted")
            }
            Strategy::Window {
                variant,
                default,
                from,
                to,
                timezone,
                days,
            } => {
                let tz: chrono_tz::Tz = timezone
                    .parse()
                    .map_err(|_| EvalError::Invalid(format!("unknown timezone '{timezone}'")))?;
                let local = now.with_timezone(&tz);
                let t = local.time();
                let wraps = from > to;
                let inside = if wraps {
                    t >= *from || t < *to
                } else {
                    t >= *from && t < *to
                };
                // the early-morning part of a wrapping window belongs to the day it started on
                let start_day = if wraps && t < *to {
                    local.weekday().pred()
                } else {
                    local.weekday()
                };
                if inside && (days.is_empty() || days.contains(&start_day)) {
                    out(variant.clone(), "window")
                } else {
                    out(default.clone(), "window_off")
                }
            }
            Strategy::Scheduled { default, changes } => {
                let v = changes
                    .iter()
                    .rev()
                    .find(|c| c.at <= now)
                    .map_or(default, |c| &c.variant);
                out(v.clone(), "scheduled")
            }
        }
    };
    if let Some((i, r)) = cfg.rules.iter().enumerate().find(|(_, r)| matches(r, ctx)) {
        let (variant, reason) = match (&r.variant, &r.buckets, &r.strategy) {
            (Some(v), _, _) => (v.clone(), "rule"),
            (None, Some(b), _) => (
                pick(&weights(b), point(&Stickiness::Id)?),
                "rule_percentage",
            ),
            (None, None, Some(st)) => (run(st)?.variant, "rule_strategy"),
            (None, None, None) => {
                return Err(EvalError::Invalid(format!("rule {} serves nothing", i + 1)));
            }
        };
        return Ok(Outcome {
            variant,
            reason,
            rule: Some(i),
        });
    }
    run(&cfg.strategy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Weekday};

    fn cfg(strategy: Strategy) -> EnvConfig {
        EnvConfig {
            enabled: true,
            off_variant: None,
            salt: Some("s".into()),
            strategy,
            overrides: Default::default(),
            rules: vec![],
        }
    }
    fn b(v: &[(&str, f64)]) -> Vec<Bucket> {
        v.iter()
            .map(|(a, w)| Bucket {
                variant: a.to_string(),
                weight: *w,
            })
            .collect()
    }
    fn ev(
        c: &EnvConfig,
        id: Option<&str>,
        attempt: Option<u32>,
        now: DateTime<Utc>,
    ) -> Result<Outcome, EvalError> {
        evaluate(
            "default",
            "f",
            c,
            &Ctx {
                subject_id: id,
                attempt,
                country: None,
                region: None,
                plan: None,
                segments: &Default::default(),
                geo: &Default::default(),
            },
            now,
        )
    }

    #[test]
    fn percentage_is_sticky_and_balanced() {
        let c = cfg(Strategy::Percentage {
            stickiness: Stickiness::Id,
            buckets: b(&[("A", 50.0), ("B", 50.0)]),
        });
        let now = Utc::now();
        let mut a = 0;
        for i in 0..10_000 {
            let id = format!("u{i}");
            let v = ev(&c, Some(&id), None, now).unwrap().variant;
            assert_eq!(v, ev(&c, Some(&id), None, now).unwrap().variant);
            a += (v == "A") as i32;
        }
        assert!((4700..5300).contains(&a), "A count {a}");
    }

    #[test]
    fn random_stickiness_needs_no_id_but_id_does() {
        let r = cfg(Strategy::Percentage {
            stickiness: Stickiness::Random,
            buckets: b(&[("A", 50.0), ("B", 50.0)]),
        });
        assert!(ev(&r, None, None, Utc::now()).is_ok());
        let s = cfg(Strategy::Percentage {
            stickiness: Stickiness::Id,
            buckets: b(&[("A", 50.0), ("B", 50.0)]),
        });
        assert!(matches!(
            ev(&s, None, None, Utc::now()),
            Err(EvalError::Missing("subject_id"))
        ));
    }

    #[test]
    fn phased_rollout_keeps_existing_members() {
        let t = Utc::now();
        let c = cfg(Strategy::Phased {
            stickiness: Stickiness::Id,
            ramp: Ramp::Step,
            steps: vec![
                Phase {
                    at: t - Duration::hours(1),
                    buckets: b(&[("true", 25.0), ("false", 75.0)]),
                },
                Phase {
                    at: t + Duration::hours(1),
                    buckets: b(&[("true", 50.0), ("false", 50.0)]),
                },
            ],
        });
        let (mut first, mut second) = (0, 0);
        for i in 0..10_000 {
            let id = format!("u{i}");
            let v1 = ev(&c, Some(&id), None, t).unwrap().variant == "true";
            let v2 = ev(&c, Some(&id), None, t + Duration::hours(2))
                .unwrap()
                .variant
                == "true";
            assert!(!v1 || v2, "{id} left the rollout when it grew");
            first += v1 as i32;
            second += v2 as i32;
        }
        assert!((2300..2700).contains(&first), "phase 1 {first}");
        assert!((4700..5300).contains(&second), "phase 2 {second}");
        // before the first phase starts: off variant
        let early = ev(&c, Some("u1"), None, t - Duration::hours(2)).unwrap();
        assert_eq!(
            (early.variant.as_str(), early.reason),
            ("false", "before_first_phase")
        );
    }

    #[test]
    fn linear_ramp_interpolates() {
        let t = Utc::now();
        let c = cfg(Strategy::Phased {
            stickiness: Stickiness::Id,
            ramp: Ramp::Linear,
            steps: vec![
                Phase {
                    at: t,
                    buckets: b(&[("true", 25.0), ("false", 75.0)]),
                },
                Phase {
                    at: t + Duration::hours(2),
                    buckets: b(&[("true", 50.0), ("false", 50.0)]),
                },
            ],
        });
        let n = (0..20_000)
            .filter(|i| {
                ev(&c, Some(&format!("u{i}")), None, t + Duration::hours(1))
                    .unwrap()
                    .variant
                    == "true"
            })
            .count();
        assert!((7300..7700).contains(&n), "expected ~37.5%, got {n}/20000"); // 37.5% of 20000 = 7500
    }

    #[test]
    fn rotation_walks_all_variants_then_follows_after() {
        let vs = |a| Strategy::Rotation {
            variants: ["A", "B", "C"]
                .iter()
                .map(|v| Weighted {
                    variant: v.to_string(),
                    weight: 1.0,
                })
                .collect(),
            after: a,
        };
        let now = Utc::now();
        let c = cfg(vs(After::Cycle));
        let mut firsts = std::collections::HashMap::new();
        for i in 0..300 {
            let id = format!("u{i}");
            let seq: Vec<_> = (1..=4)
                .map(|a| ev(&c, Some(&id), Some(a), now).unwrap().variant)
                .collect();
            let mut set = seq[..3].to_vec();
            set.sort();
            assert_eq!(set, ["A", "B", "C"], "{id}: {seq:?}");
            assert_eq!(seq[3], seq[0]);
            *firsts.entry(seq[0].clone()).or_insert(0) += 1;
        }
        assert!(firsts.values().all(|n| (60..140).contains(n)), "{firsts:?}"); // starting point is spread out
        let r = ev(&cfg(vs(After::Random)), Some("u1"), Some(4), now).unwrap();
        assert_eq!(r.reason, "rotation_exhausted");
        assert!(matches!(
            ev(&c, Some("u1"), None, now),
            Err(EvalError::Missing("attempt"))
        ));
        assert!(matches!(
            ev(&c, Some("u1"), Some(0), now),
            Err(EvalError::Invalid(_))
        ));
    }

    #[test]
    fn window_follows_wall_clock_in_its_timezone() {
        let at = |s: &str| s.parse::<DateTime<Utc>>().unwrap();
        let win = |from: &str, to: &str, tz: &str, days: Vec<Weekday>| {
            cfg(Strategy::Window {
                variant: "true".into(),
                default: "false".into(),
                from: from.parse().unwrap(),
                to: to.parse().unwrap(),
                timezone: tz.into(),
                days,
            })
        };
        let v = |c: &EnvConfig, now: &str| ev(c, None, None, at(now)).unwrap().variant;
        // 08:00-20:00 Kolkata (UTC+5:30) = 02:30-14:30 UTC
        let day = win("08:00", "20:00", "Asia/Kolkata", vec![]);
        assert_eq!(v(&day, "2026-01-01T02:29:00Z"), "false");
        assert_eq!(v(&day, "2026-01-01T02:30:00Z"), "true");
        assert_eq!(v(&day, "2026-01-01T14:29:00Z"), "true");
        assert_eq!(v(&day, "2026-01-01T14:30:00Z"), "false");
        // wraps midnight, UTC
        let night = win("22:00", "06:00", "UTC", vec![]);
        assert_eq!(
            (
                v(&night, "2026-01-01T23:00:00Z"),
                v(&night, "2026-01-02T03:00:00Z"),
                v(&night, "2026-01-01T12:00:00Z")
            ),
            ("true".into(), "true".into(), "false".into())
        );
        // weekdays: 2026-01-01 is a Thursday
        assert_eq!(
            v(
                &win("08:00", "20:00", "UTC", vec![Weekday::Thu]),
                "2026-01-01T10:00:00Z"
            ),
            "true"
        );
        assert_eq!(
            v(
                &win("08:00", "20:00", "UTC", vec![Weekday::Mon]),
                "2026-01-01T10:00:00Z"
            ),
            "false"
        );
        assert_eq!(
            ev(&day, None, None, at("2026-01-01T03:00:00Z"))
                .unwrap()
                .reason,
            "window"
        );
    }

    #[test]
    fn scheduled_switches_on_time() {
        let t = Utc::now();
        let c = cfg(Strategy::Scheduled {
            default: "true".into(),
            changes: vec![
                Change {
                    at: t + Duration::hours(1),
                    variant: "false".into(),
                },
                Change {
                    at: t + Duration::hours(2),
                    variant: "true".into(),
                },
            ],
        });
        let at = |h| {
            ev(&c, None, None, t + Duration::minutes(h))
                .unwrap()
                .variant
        };
        assert_eq!(
            (at(0), at(61), at(121)),
            ("true".into(), "false".into(), "true".into())
        );
    }

    #[test]
    fn disabled_and_overrides() {
        let mut c = cfg(Strategy::Static {
            variant: "true".into(),
        });
        c.overrides.insert("vip".into(), "false".into());
        assert_eq!(
            ev(&c, Some("vip"), None, Utc::now()).unwrap().reason,
            "override"
        );
        assert_eq!(ev(&c, None, None, Utc::now()).unwrap().variant, "true");
        c.enabled = false;
        let o = ev(&c, Some("x"), None, Utc::now()).unwrap();
        assert_eq!((o.variant.as_str(), o.reason), ("false", "disabled"));
    }
    fn rule(countries: &[&str], regions: &[&str], plans: &[&str], variant: &str) -> Rule {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect();
        Rule {
            description: String::new(),
            countries: v(countries),
            country_groups: vec![],
            regions: v(regions),
            plans: v(plans),
            segments: vec![],
            negate: false,
            variant: Some(variant.into()),
            buckets: None,
            strategy: None,
        }
    }
    fn at(
        c: &EnvConfig,
        id: Option<&str>,
        country: Option<&str>,
        region: Option<&str>,
        plan: Option<&str>,
    ) -> Outcome {
        let (country, region, plan) = attributes(country, region, plan).unwrap();
        let ctx = Ctx {
            subject_id: id,
            attempt: None,
            country: country.as_deref(),
            region: region.as_deref(),
            plan: plan.as_deref(),
            segments: &Default::default(),
            geo: &Default::default(),
        };
        evaluate("default", "f", c, &ctx, Utc::now()).unwrap()
    }
    #[test]
    fn rules_target_country_region_and_plan() {
        let mut c = cfg(Strategy::Static {
            variant: "false".into(),
        });
        c.rules = vec![
            rule(&[], &["US-CA"], &[], "true"),
            rule(&["DE", "FR"], &[], &["pro", "enterprise"], "true"),
        ];
        let v = |c: &EnvConfig, country, region, plan| {
            let o = at(c, None, country, region, plan);
            (o.variant, o.reason, o.rule)
        };
        // regions are case-insensitive opaque identifiers
        assert_eq!(
            v(&c, Some("us"), Some("us-ca"), None),
            ("true".into(), "rule", Some(0))
        );
        assert_eq!(v(&c, Some("US"), Some("NY"), None).1, "static");
        assert_eq!(v(&c, None, Some("asia-south1"), None).1, "static");
        // countries AND plans
        assert_eq!(v(&c, Some("DE"), None, Some("pro")).2, Some(1));
        assert_eq!(v(&c, Some("DE"), None, Some("free")).1, "static");
        assert_eq!(v(&c, Some("DE"), None, None).1, "static");
        // Region does not imply or constrain country.
        assert_eq!(v(&c, None, Some("FR-75"), Some("enterprise")).1, "static");
        // negate: everyone outside the US
        c.rules = vec![Rule {
            negate: true,
            ..rule(&["US"], &[], &[], "true")
        }];
        assert_eq!(v(&c, Some("GB"), None, None).1, "rule");
        assert_eq!(v(&c, None, None, None).1, "rule");
        assert_eq!(v(&c, Some("US"), None, None).1, "static");
        // overrides still win, disabled still wins
        c.overrides.insert("qa".into(), "false".into());
        assert_eq!(
            at(&c, Some("qa"), Some("GB"), None, None).reason,
            "override"
        );
        c.enabled = false;
        assert_eq!(at(&c, None, Some("GB"), None, None).reason, "disabled");
    }
    #[test]
    fn rule_percentage_is_sticky_and_needs_subject() {
        let mut c = cfg(Strategy::Static {
            variant: "false".into(),
        });
        c.rules = vec![Rule {
            variant: None,
            buckets: Some(b(&[("true", 20.0), ("false", 80.0)])),
            ..rule(&[], &[], &["pro"], "")
        }];
        let n = (0..10_000)
            .filter(|i| at(&c, Some(&format!("u{i}")), None, None, Some("pro")).variant == "true")
            .count();
        assert!((1800..2200).contains(&n), "{n}");
        let ctx = Ctx {
            subject_id: None,
            attempt: None,
            country: None,
            region: None,
            plan: Some("pro"),
            segments: &Default::default(),
            geo: &Default::default(),
        };
        assert!(matches!(
            evaluate("default", "f", &c, &ctx, Utc::now()),
            Err(EvalError::Missing("subject_id"))
        ));
    }
    #[test]
    fn attributes_are_checked() {
        assert!(attributes(Some("USA"), None, None).is_err());
        assert!(attributes(None, Some(""), None).is_ok());
        assert!(attributes(Some("US"), Some("asia south1"), None).is_err());
        assert!(attributes(Some("US"), Some("DE-BY"), None).is_ok());
        assert!(attributes(None, None, Some("pro plan")).is_err());
        assert_eq!(
            attributes(Some(" in "), Some("asia-south1"), Some("pro")).unwrap(),
            (
                Some("IN".into()),
                Some("ASIA-SOUTH1".into()),
                Some("pro".into())
            )
        );
    }
    #[test]
    fn rules_use_named_segments() {
        let seg = |c: &[&str], r: &[&str], p: &[&str]| Segment {
            countries: c.iter().map(|x| x.to_string()).collect(),
            regions: r.iter().map(|x| x.to_string()).collect(),
            plans: p.iter().map(|x| x.to_string()).collect(),
            ..Default::default()
        };
        let segments: Segments = [
            ("eu-paid".to_string(), seg(&["DE", "FR"], &[], &["pro"])),
            ("california".to_string(), seg(&[], &["US-CA"], &[])),
        ]
        .into();
        let run = |c: &EnvConfig, country, region, plan| {
            let (country, region, plan) = attributes(country, region, plan).unwrap();
            let ctx = Ctx {
                subject_id: None,
                attempt: None,
                country: country.as_deref(),
                region: region.as_deref(),
                plan: plan.as_deref(),
                segments: &segments,
                geo: &Default::default(),
            };
            evaluate("default", "f", c, &ctx, Utc::now())
                .unwrap()
                .reason
        };
        let mut c = cfg(Strategy::Static {
            variant: "false".into(),
        });
        let with = |names: &[&str], plans: &[&str], negate| Rule {
            segments: names.iter().map(|x| x.to_string()).collect(),
            negate,
            ..rule(&[], &[], plans, "true")
        };
        // inside a segment: its own lists are ANDed (country AND plan)
        c.rules = vec![with(&["eu-paid"], &[], false)];
        assert_eq!(run(&c, Some("DE"), None, Some("pro")), "rule");
        assert_eq!(run(&c, Some("DE"), None, Some("free")), "static");
        assert_eq!(run(&c, Some("US"), None, Some("pro")), "static");
        // several segments: any one is enough
        c.rules = vec![with(&["eu-paid", "california"], &[], false)];
        assert_eq!(run(&c, Some("US"), Some("US-CA"), None), "rule");
        // segment AND the rule's own lists
        c.rules = vec![with(&["eu-paid", "california"], &["pro"], false)];
        assert_eq!(run(&c, Some("US"), Some("US-CA"), None), "static");
        assert_eq!(run(&c, Some("US"), Some("US-CA"), Some("pro")), "rule");
        // negate flips the whole condition
        c.rules = vec![with(&["eu-paid"], &[], true)];
        assert_eq!(run(&c, Some("US"), None, None), "rule");
        assert_eq!(run(&c, Some("DE"), None, Some("pro")), "static");
        // a missing segment never matches, negated or not
        c.rules = vec![with(&["gone"], &[], false), with(&["gone"], &[], true)];
        assert_eq!(run(&c, Some("US"), None, None), "static");
        assert_eq!(referenced(&c).into_iter().collect::<Vec<_>>(), ["gone"]);
    }
    #[test]
    fn segments_nest_and_negate() {
        let seg = |c: &[&str], p: &[&str], nested: &[&str], negate| Segment {
            countries: c.iter().map(|x| x.to_string()).collect(),
            plans: p.iter().map(|x| x.to_string()).collect(),
            segments: nested.iter().map(|x| x.to_string()).collect(),
            negate,
            ..Default::default()
        };
        let segments: Segments = [
            ("eu".to_string(), seg(&["DE", "FR"], &[], &[], false)),
            ("paid".to_string(), seg(&[], &["pro"], &[], false)),
            ("eu-paid".to_string(), seg(&[], &[], &["eu"], false)),
            ("not-us".to_string(), seg(&["US"], &[], &[], true)),
            // nested AND own lists: in eu or paid, and on plan pro
            (
                "mix".to_string(),
                seg(&[], &["pro"], &["eu", "paid"], false),
            ),
            // negated nesting: neither eu nor paid
            ("neither".to_string(), seg(&[], &[], &["eu", "paid"], true)),
            ("loop-a".to_string(), seg(&[], &[], &["loop-b"], false)),
            ("loop-b".to_string(), seg(&[], &[], &["loop-a"], false)),
            ("broken".to_string(), seg(&[], &[], &["gone"], false)),
        ]
        .into();
        let mut c = cfg(Strategy::Static {
            variant: "false".into(),
        });
        let mut run = |name: &str, negate, country, plan| {
            c.rules = vec![Rule {
                segments: vec![name.into()],
                negate,
                ..rule(&[], &[], &[], "true")
            }];
            let (country, region, plan) = attributes(country, None, plan).unwrap();
            let ctx = Ctx {
                subject_id: None,
                attempt: None,
                country: country.as_deref(),
                region: region.as_deref(),
                plan: plan.as_deref(),
                segments: &segments,
                geo: &Default::default(),
            };
            evaluate("default", "f", &c, &ctx, Utc::now())
                .unwrap()
                .reason
                == "rule"
        };
        assert!(run("eu-paid", false, Some("DE"), None)); // through the nested segment
        assert!(!run("eu-paid", false, Some("US"), None));
        // segment-level negate
        assert!(run("not-us", false, Some("GB"), None));
        assert!(!run("not-us", false, Some("US"), None));
        // negate on the segment and on the rule cancel out
        assert!(run("not-us", true, Some("US"), None));
        // nested segments are OR, own lists are AND
        assert!(run("mix", false, Some("DE"), Some("pro")));
        assert!(!run("mix", false, Some("DE"), Some("free")));
        assert!(run("mix", false, None, Some("pro")));
        // a negated segment over nested ones
        assert!(run("neither", false, Some("US"), Some("free")));
        assert!(!run("neither", false, Some("DE"), Some("free")));
        // loops, missing nested segments and unknown names never match, negated or not
        for n in ["loop-a", "broken", "nope"] {
            assert!(!run(n, false, Some("DE"), None), "{n}");
            assert!(!run(n, true, Some("DE"), None), "{n} negated");
        }
    }

    fn ctx_with<'a>(
        geo: &'a crate::geo::Geo,
        country: Option<&'a str>,
        region: Option<&'a str>,
    ) -> Ctx<'a> {
        Ctx {
            subject_id: Some("u1"),
            attempt: Some(1),
            country,
            region,
            plan: None,
            segments: Box::leak(Box::default()),
            geo,
        }
    }
    #[test]
    fn a_rule_can_run_any_strategy() {
        let mut c = cfg(Strategy::Static {
            variant: "false".into(),
        });
        let now = Utc::now();
        let mut r = rule(&[], &[], &["pro"], "");
        r.variant = None;
        r.strategy = Some(Strategy::Scheduled {
            default: "false".into(),
            changes: vec![Change {
                at: now - Duration::hours(1),
                variant: "true".into(),
            }],
        });
        c.rules = vec![r];
        let o = at(&c, None, None, None, Some("pro"));
        assert_eq!(
            (o.variant.as_str(), o.reason, o.rule),
            ("true", "rule_strategy", Some(0))
        );
        // other plans fall through to the flag's own strategy
        assert_eq!(at(&c, None, None, None, Some("free")).variant, "false");
        // a strategy that needs an id still asks for it
        c.rules[0].strategy = Some(Strategy::Rotation {
            variants: vec![Weighted {
                variant: "true".into(),
                weight: 1.0,
            }],
            after: After::First,
        });
        let (_, _, plan) = attributes(None, None, Some("pro")).unwrap();
        let ctx = Ctx {
            subject_id: Some("u1"),
            attempt: None,
            country: None,
            region: None,
            plan: plan.as_deref(),
            segments: &Default::default(),
            geo: &Default::default(),
        };
        assert!(matches!(
            evaluate("default", "f", &c, &ctx, now),
            Err(EvalError::Missing("attempt"))
        ));
    }
    #[test]
    fn country_groups_match_and_a_missing_group_never_matches() {
        let geo = crate::geo::Geo::default();
        let mut r = rule(&[], &[], &[], "true");
        r.country_groups = vec!["EU".into()];
        let mut c = cfg(Strategy::Static {
            variant: "false".into(),
        });
        c.rules = vec![r];
        let run = |c: &EnvConfig, country| {
            evaluate(
                "default",
                "f",
                c,
                &ctx_with(&geo, country, None),
                Utc::now(),
            )
            .unwrap()
            .variant
        };
        assert_eq!(run(&c, Some("DE")), "true");
        assert_eq!(run(&c, Some("US")), "false");
        assert_eq!(run(&c, None), "false");
        // countries and groups together are one list
        c.rules[0].countries = vec!["US".into()];
        assert_eq!(run(&c, Some("US")), "true");
        // negated: everyone outside the group, but an unknown group matches nobody
        c.rules[0].countries = vec![];
        c.rules[0].negate = true;
        assert_eq!(run(&c, Some("US")), "true");
        assert_eq!(run(&c, Some("DE")), "false");
        c.rules[0].country_groups = vec!["GONE".into()];
        assert_eq!(run(&c, Some("US")), "false");
    }
    #[test]
    fn region_aliases_match_each_other_in_rules_and_requests() {
        let mut geo = crate::geo::Geo::default();
        geo.register("asia-south-1", &["Mumbai", "BOM", "Asia/Mumbai"]);
        let mut c = cfg(Strategy::Static {
            variant: "false".into(),
        });
        c.rules = vec![rule(&[], &["BOM"], &[], "true")];
        for caller in ["mumbai", "ASIA-SOUTH-1", "asia/mumbai"] {
            let region = geo.canon(caller);
            let ctx = ctx_with(&geo, None, Some(&region));
            assert_eq!(
                evaluate("default", "f", &c, &ctx, Utc::now())
                    .unwrap()
                    .variant,
                "true",
                "{caller}"
            );
        }
        let region = geo.canon("eu-west-1");
        let ctx = ctx_with(&geo, None, Some(&region));
        assert_eq!(
            evaluate("default", "f", &c, &ctx, Utc::now())
                .unwrap()
                .variant,
            "false"
        );
    }
}
