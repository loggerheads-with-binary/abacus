//! Shared geography for targeting: the region registry (a canonical region and the aliases that mean the same
//! place, e.g. `asia-south-1` = Mumbai = BOM = Asia/Mumbai) and country groups (built-in continents and the EU,
//! plus custom ones). Both are global, like tags, and only admins change them. Evaluation reads them through a
//! short-lived in-process cache, so a change reaches other server instances within `TTL`.
use crate::{
    AppState,
    api::{R, bad},
    auth::authenticate,
    db::{self, Target},
    error::AppError,
    model::{EnvConfig, valid_country, valid_group, valid_plan, valid_region},
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    routing::{get, put},
};
use chrono::Utc;
use libsql::{Connection, Database, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
const TTL: Duration = Duration::from_secs(15);
const MAX_ALIASES: usize = 50;
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/geo/groups", get(list_groups).post(create_group))
        .route(
            "/v1/geo/groups/:name",
            put(update_group).delete(delete_group),
        )
        .route("/v1/geo/regions", get(list_regions).post(create_region))
        .route(
            "/v1/geo/regions/:name",
            put(update_region).delete(delete_region),
        )
}
// ---------- built-in country groups ----------
const AF: &str = "DZ AO BJ BW BF BI CV CM CF TD KM CG CD CI DJ EG GQ ER SZ ET GA GM GH GN GW KE LS LR LY MG MW ML MR MU YT MA MZ NA NE NG RE RW SH ST SN SC SL SO ZA SS SD TZ TG TN UG EH ZM ZW";
const AN: &str = "AQ BV TF HM GS";
const AS: &str = "AF AM AZ BH BD BT IO BN KH CN CX CC GE HK IN ID IR IQ IL JP JO KZ KW KG LA LB MO MY MV MN MM NP KP OM PK PS PH QA SA SG KR LK SY TW TJ TH TL TR TM AE UZ VN YE";
const EUROPE: &str = "AX AL AD AT BY BE BA BG HR CY CZ DK EE FO FI FR DE GI GR GG VA HU IS IE IM IT JE LV LI LT LU MT MD MC ME NL MK NO PL PT RO RU SM RS SK SI ES SJ SE CH UA GB";
const NA: &str = "AI AG AW BS BB BZ BM BQ VG CA KY CR CU CW DM DO SV GL GD GP GT HT HN JM MQ MX MS NI PA PR BL KN LC MF PM VC SX TT TC US VI";
const SA: &str = "AR BO BR CL CO EC FK GF GY PY PE SR UY VE";
const OC: &str = "AS AU CK FJ PF GU KI MH FM NR NC NZ NU NF MP PW PG PN WS SB TK TO TV UM VU WF";
const EU: &str = "AT BE BG HR CY CZ DK EE FI FR DE GR HU IE IT LV LT LU MT NL PL PT RO SK SI ES SE";
const EEA_EXTRA: &str = "IS LI NO";
/// (name, label, what it is made of). A name made of other groups joins them.
const BUILTIN: &[(&str, &str, &[&str])] = &[
    ("AF", "Africa", &[AF]),
    ("AN", "Antarctica", &[AN]),
    ("AS", "Asia", &[AS]),
    ("EUROPE", "Europe (the continent)", &[EUROPE]),
    (
        "NA",
        "North America (incl. Central America and the Caribbean)",
        &[NA],
    ),
    ("OC", "Oceania", &[OC]),
    ("SA", "South America", &[SA]),
    ("AMERICAS", "North and South America", &[NA, SA]),
    ("EU", "European Union (27 members)", &[EU]),
    (
        "EEA",
        "European Economic Area (EU plus IS, LI, NO)",
        &[EU, EEA_EXTRA],
    ),
];
/// The continents, for analytics: every country belongs to exactly one.
pub const CONTINENTS: [&str; 7] = ["AF", "AN", "AS", "EUROPE", "NA", "OC", "SA"];
pub fn builtin(name: &str) -> Option<Vec<&'static str>> {
    let (_, _, parts) = BUILTIN.iter().find(|(n, _, _)| *n == name)?;
    let mut v: Vec<&str> = parts.iter().flat_map(|p| p.split(' ')).collect();
    v.sort_unstable();
    Some(v)
}
pub fn is_builtin(name: &str) -> bool {
    BUILTIN.iter().any(|(n, _, _)| *n == name)
}
/// The continent (a built-in group name) a country belongs to.
pub fn continent_of(country: &str) -> Option<&'static str> {
    CONTINENTS
        .into_iter()
        .find(|c| builtin(c).is_some_and(|l| l.contains(&country)))
}
// ---------- what evaluation reads ----------
#[derive(Default, Debug)]
pub struct Geo {
    /// UPPERCASE region name or alias -> the registered region name.
    aliases: HashMap<String, String>,
    /// Custom groups: name -> countries.
    groups: HashMap<String, Vec<String>>,
}
impl Geo {
    #[cfg(test)]
    pub fn register(&mut self, name: &str, aliases: &[&str]) {
        for a in std::iter::once(&name).chain(aliases) {
            self.aliases.insert(a.to_ascii_uppercase(), name.into());
        }
    }
    /// The registered name for a region or one of its aliases, otherwise the input uppercased.
    /// Rules and callers both go through this, so any spelling meets any other.
    pub fn canon(&self, region: &str) -> String {
        let up = region.trim().to_ascii_uppercase();
        self.aliases.get(&up).cloned().unwrap_or(up)
    }
    /// Whether `country` is in group `name`. None = no such group (never matches, even when negated).
    pub fn in_group(&self, name: &str, country: &str) -> Option<bool> {
        if let Some(l) = builtin(name) {
            return Some(l.contains(&country));
        }
        self.groups
            .get(name)
            .map(|l| l.iter().any(|c| c == country))
    }
}
static CACHE: Mutex<Option<(Instant, Arc<Geo>)>> = Mutex::new(None);
fn forget() {
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
pub async fn load(db: &Database) -> Result<Arc<Geo>, AppError> {
    if let Some((at, g)) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
        && at.elapsed() < TTL
    {
        return Ok(g.clone());
    }
    let c = db::connect(db).await?;
    let mut geo = Geo::default();
    let mut rows = c.query("SELECT name FROM regions", ()).await?;
    while let Some(r) = rows.next().await? {
        let n = db::s(&r, 0)?;
        geo.aliases.insert(n.to_ascii_uppercase(), n);
    }
    drop(rows);
    let mut rows = c
        .query("SELECT alias, region FROM region_aliases", ())
        .await?;
    while let Some(r) = rows.next().await? {
        geo.aliases
            .insert(db::s(&r, 0)?.to_ascii_uppercase(), db::s(&r, 1)?);
    }
    drop(rows);
    let mut rows = c
        .query("SELECT name, countries FROM country_groups", ())
        .await?;
    while let Some(r) = rows.next().await? {
        geo.groups
            .insert(db::s(&r, 0)?, serde_json::from_str(&db::s(&r, 1)?)?);
    }
    let geo = Arc::new(geo);
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), geo.clone()));
    Ok(geo)
}
/// Rejects a config whose rules name a country group that exists neither as built-in nor as custom group.
pub async fn check_refs(c: &Connection, cfg: &EnvConfig) -> Result<(), AppError> {
    check_groups(c, cfg.rules.iter().flat_map(|r| &r.country_groups)).await
}
pub async fn check_groups<'a>(
    c: &Connection,
    names: impl Iterator<Item = &'a String>,
) -> Result<(), AppError> {
    for n in names.collect::<BTreeSet<_>>() {
        if !is_builtin(n) && !db::exists(c, "country_groups", n).await? {
            return Err(bad(&format!("unknown country group '{n}'")));
        }
    }
    Ok(())
}
// ---------- country groups ----------
#[derive(Deserialize)]
struct GroupBody {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    countries: Vec<String>,
}
fn clean_group(b: &GroupBody) -> Result<(String, Vec<String>), AppError> {
    if b.description.len() > 1000 {
        return Err(bad("description must be at most 1000 characters"));
    }
    let mut c: Vec<String> = b
        .countries
        .iter()
        .map(|c| c.trim().to_ascii_uppercase())
        .collect();
    c.sort();
    c.dedup();
    if c.is_empty() || c.len() > 300 {
        return Err(bad("a group needs 1 to 300 countries"));
    }
    if let Some(x) = c.iter().find(|x| !valid_country(x)) {
        return Err(bad(&format!(
            "'{x}' is not an ISO 3166-1 alpha-2 country code (e.g. US)"
        )));
    }
    Ok((b.description.clone(), c))
}
fn check_group_name(n: &str) -> Result<(), AppError> {
    if !valid_group(n) {
        return Err(bad(
            "group name must be 1-32 capital letters, digits, '-' or '_'",
        ));
    }
    if is_builtin(n) {
        return Err(bad(&format!(
            "'{n}' is a built-in group and cannot be changed"
        )));
    }
    Ok(())
}
async fn list_groups(State(s): State<AppState>, h: HeaderMap) -> R {
    authenticate(&s, &h).await?;
    let c = db::connect(&s.db).await?;
    let mut out: Vec<Value> = BUILTIN
        .iter()
        .map(|(n, label, _)| {
            json!({ "name": n, "description": label, "builtin": true, "countries": builtin(n) })
        })
        .collect();
    let mut rows = c
        .query(
            "SELECT name, description, countries, created_by, created_at FROM country_groups ORDER BY name",
            (),
        )
        .await?;
    while let Some(r) = rows.next().await? {
        out.push(json!({
            "name": db::s(&r, 0)?, "description": db::s(&r, 1)?, "builtin": false,
            "countries": serde_json::from_str::<Value>(&db::s(&r, 2)?)?,
            "created_by": db::opt(&r, 3), "created_at": db::s(&r, 4)?,
        }));
    }
    drop(rows);
    for g in out.iter_mut().filter(|g| g["builtin"] == false) {
        g["used_by"] = json!(group_usage(&c, g["name"].as_str().unwrap_or_default()).await?);
    }
    Ok(Json(json!(out)))
}
/// "ns/flag (env)" for every config, and "ns/segment segment" for every segment, that names the group.
async fn group_usage(c: &Connection, name: &str) -> Result<Vec<String>, AppError> {
    let mut out = vec![];
    let mut rows = c
        .query(
            "SELECT DISTINCT fc.namespace || '/' || fc.flag_key || ' (' || fc.env || ')'
             FROM flag_configs fc, json_each(fc.config, '$.rules') r, json_each(r.value, '$.country_groups') g
             WHERE g.value = ?1 ORDER BY 1",
            params![name],
        )
        .await?;
    while let Some(r) = rows.next().await? {
        out.push(db::s(&r, 0)?);
    }
    drop(rows);
    let mut rows = c
        .query(
            "SELECT DISTINCT s.namespace || '/' || s.name || ' (segment)'
             FROM segments s, json_each(s.definition, '$.country_groups') g WHERE g.value = ?1 ORDER BY 1",
            params![name],
        )
        .await?;
    while let Some(r) = rows.next().await? {
        out.push(db::s(&r, 0)?);
    }
    Ok(out)
}
async fn create_group(State(s): State<AppState>, h: HeaderMap, Json(b): Json<GroupBody>) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    check_group_name(&b.name)?;
    let (description, countries) = clean_group(&b)?;
    let c = db::connect(&s.db).await?;
    if db::exists(&c, "country_groups", &b.name).await? {
        return Err(AppError::Conflict(
            "a group with that name already exists".into(),
        ));
    }
    let now = Utc::now().to_rfc3339();
    c.execute(
        "INSERT INTO country_groups(name, description, countries, created_by, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
        params![b.name.as_str(), description.as_str(), serde_json::to_string(&countries)?, p.actor.as_str(), now.as_str()],
    )
    .await?;
    let after = json!({ "name": b.name, "description": description, "countries": countries });
    db::audit(
        &c,
        &p.actor,
        "country_group.create",
        Target::default(),
        None,
        Some(&after),
    )
    .await?;
    forget();
    Ok(Json(after))
}
async fn update_group(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(name): Path<String>,
    Json(b): Json<GroupBody>,
) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    check_group_name(&name)?;
    let (description, countries) = clean_group(&b)?;
    let c = db::connect(&s.db).await?;
    let mut r = c
        .query(
            "SELECT description, countries FROM country_groups WHERE name = ?1",
            params![name.as_str()],
        )
        .await?;
    let Some(old) = r.next().await? else {
        return Err(AppError::NotFound("group not found".into()));
    };
    let before = json!({ "name": name, "description": db::s(&old, 0)?, "countries": serde_json::from_str::<Value>(&db::s(&old, 1)?)? });
    drop(r);
    c.execute(
        "UPDATE country_groups SET description = ?1, countries = ?2, updated_at = ?3 WHERE name = ?4",
        params![description.as_str(), serde_json::to_string(&countries)?, Utc::now().to_rfc3339(), name.as_str()],
    )
    .await?;
    let after = json!({ "name": name, "description": description, "countries": countries });
    db::audit(
        &c,
        &p.actor,
        "country_group.update",
        Target::default(),
        Some(&before),
        Some(&after),
    )
    .await?;
    forget();
    Ok(Json(after))
}
async fn delete_group(State(s): State<AppState>, h: HeaderMap, Path(name): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    let c = db::connect(&s.db).await?;
    if !db::exists(&c, "country_groups", &name).await? {
        return Err(AppError::NotFound("group not found".into()));
    }
    let used = group_usage(&c, &name).await?;
    if !used.is_empty() {
        return Err(AppError::Conflict(format!(
            "the group is used by {}; remove it there first",
            used.join(", ")
        )));
    }
    c.execute(
        "DELETE FROM country_groups WHERE name = ?1",
        params![name.as_str()],
    )
    .await?;
    db::audit(
        &c,
        &p.actor,
        "country_group.delete",
        Target::default(),
        Some(&json!({ "name": name })),
        None,
    )
    .await?;
    forget();
    Ok(Json(json!({ "deleted": name })))
}
// ---------- regions ----------
#[derive(Deserialize)]
struct RegionBody {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    aliases: Vec<String>,
}
fn check_region_name(n: &str) -> Result<(), AppError> {
    // no '/', the name is a path segment; aliases (which may hold one) travel in the body
    if !valid_plan(n) {
        return Err(bad(
            "region name must be 1-64 letters, digits, '-', '_' or '.'",
        ));
    }
    Ok(())
}
/// Trimmed, valid, unique ignoring case, and not the region's own name.
fn clean_aliases(name: &str, a: &[String]) -> Result<Vec<String>, AppError> {
    if a.len() > MAX_ALIASES {
        return Err(bad(&format!("at most {MAX_ALIASES} aliases")));
    }
    let mut seen = BTreeSet::from([name.to_ascii_uppercase()]);
    let mut out = vec![];
    for x in a.iter().map(|x| x.trim()).filter(|x| !x.is_empty()) {
        if !valid_region(x) {
            return Err(bad(&format!(
                "alias '{x}': use 1-64 letters, digits, '-', '_', '.' or '/'"
            )));
        }
        if seen.insert(x.to_ascii_uppercase()) {
            out.push(x.to_string());
        }
    }
    Ok(out)
}
/// Names that a new name or alias would clash with: another region or somebody else's alias.
async fn clash(c: &Connection, word: &str, own: &str) -> Result<Option<String>, AppError> {
    let mut r = c
        .query(
            "SELECT name FROM regions WHERE name = ?1 AND name != ?2
             UNION SELECT region FROM region_aliases WHERE alias = ?1 AND region != ?2",
            params![word, own],
        )
        .await?;
    Ok(match r.next().await? {
        Some(x) => Some(db::s(&x, 0)?),
        None => None,
    })
}
async fn aliases_of(c: &Connection, name: &str) -> Result<Vec<String>, AppError> {
    let mut r = c
        .query(
            "SELECT alias FROM region_aliases WHERE region = ?1 ORDER BY alias",
            params![name],
        )
        .await?;
    let mut v = vec![];
    while let Some(x) = r.next().await? {
        v.push(db::s(&x, 0)?);
    }
    Ok(v)
}
async fn list_regions(State(s): State<AppState>, h: HeaderMap) -> R {
    authenticate(&s, &h).await?;
    let c = db::connect(&s.db).await?;
    let mut rows = c
        .query(
            "SELECT name, description, created_by, created_at FROM regions ORDER BY name",
            (),
        )
        .await?;
    let mut out = vec![];
    while let Some(r) = rows.next().await? {
        out.push(json!({
            "name": db::s(&r, 0)?, "description": db::s(&r, 1)?,
            "created_by": db::opt(&r, 2), "created_at": db::s(&r, 3)?,
        }));
    }
    drop(rows);
    for o in &mut out {
        o["aliases"] = json!(aliases_of(&c, o["name"].as_str().unwrap_or_default()).await?);
    }
    Ok(Json(json!(out)))
}
/// Replaces the region's aliases inside `tx`, refusing any name that already belongs to another region.
async fn store_aliases(tx: &Connection, name: &str, aliases: &[String]) -> Result<(), AppError> {
    tx.execute(
        "DELETE FROM region_aliases WHERE region = ?1",
        params![name],
    )
    .await?;
    for a in aliases {
        if let Some(other) = clash(tx, a, name).await? {
            return Err(AppError::Conflict(format!(
                "'{a}' is already used by the region '{other}'"
            )));
        }
        tx.execute(
            "INSERT INTO region_aliases(alias, region) VALUES (?1, ?2)",
            params![a.as_str(), name],
        )
        .await?;
    }
    Ok(())
}
async fn create_region(State(s): State<AppState>, h: HeaderMap, Json(b): Json<RegionBody>) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    check_region_name(&b.name)?;
    if b.description.len() > 1000 {
        return Err(bad("description must be at most 1000 characters"));
    }
    let aliases = clean_aliases(&b.name, &b.aliases)?;
    let c = db::connect(&s.db).await?;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    if let Some(other) = clash(&tx, &b.name, "").await? {
        return Err(AppError::Conflict(format!(
            "'{}' is already used by the region '{other}'",
            b.name
        )));
    }
    tx.execute(
        "INSERT INTO regions(name, description, created_by, created_at) VALUES (?1,?2,?3,?4)",
        params![
            b.name.as_str(),
            b.description.as_str(),
            p.actor.as_str(),
            Utc::now().to_rfc3339()
        ],
    )
    .await?;
    store_aliases(&tx, &b.name, &aliases).await?;
    let after = json!({ "name": b.name, "description": b.description, "aliases": aliases });
    db::audit(
        &tx,
        &p.actor,
        "region.create",
        Target::default(),
        None,
        Some(&after),
    )
    .await?;
    tx.commit().await?;
    forget();
    Ok(Json(after))
}
/// The name cannot change (rules and the access log use it); description and aliases can.
async fn update_region(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(name): Path<String>,
    Json(b): Json<RegionBody>,
) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    if b.description.len() > 1000 {
        return Err(bad("description must be at most 1000 characters"));
    }
    let aliases = clean_aliases(&name, &b.aliases)?;
    let c = db::connect(&s.db).await?;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    let mut r = tx
        .query(
            "SELECT description FROM regions WHERE name = ?1",
            params![name.as_str()],
        )
        .await?;
    let Some(old) = r.next().await? else {
        return Err(AppError::NotFound("region not found".into()));
    };
    let before = json!({ "name": name, "description": db::s(&old, 0)?, "aliases": aliases_of(&tx, &name).await? });
    drop(r);
    tx.execute(
        "UPDATE regions SET description = ?1 WHERE name = ?2",
        params![b.description.as_str(), name.as_str()],
    )
    .await?;
    store_aliases(&tx, &name, &aliases).await?;
    let after = json!({ "name": name, "description": b.description, "aliases": aliases });
    db::audit(
        &tx,
        &p.actor,
        "region.update",
        Target::default(),
        Some(&before),
        Some(&after),
    )
    .await?;
    tx.commit().await?;
    forget();
    Ok(Json(after))
}
async fn delete_region(State(s): State<AppState>, h: HeaderMap, Path(name): Path<String>) -> R {
    let p = authenticate(&s, &h).await?;
    p.require_admin()?;
    let c = db::connect(&s.db).await?;
    let tx = c
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    let before = json!({ "name": name, "aliases": aliases_of(&tx, &name).await? });
    tx.execute(
        "DELETE FROM region_aliases WHERE region = ?1",
        params![name.as_str()],
    )
    .await?;
    if tx
        .execute(
            "DELETE FROM regions WHERE name = ?1",
            params![name.as_str()],
        )
        .await?
        == 0
    {
        return Err(AppError::NotFound("region not found".into()));
    }
    db::audit(
        &tx,
        &p.actor,
        "region.delete",
        Target::default(),
        Some(&before),
        None,
    )
    .await?;
    tx.commit().await?;
    forget();
    Ok(Json(json!({ "deleted": name })))
}
/// Drops the cached geography; for code that writes the tables another way (import).
pub fn invalidate() {
    forget();
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continents_partition_the_world() {
        let mut seen = HashMap::new();
        for c in CONTINENTS {
            for x in builtin(c).unwrap() {
                assert!(valid_country(x), "{x}");
                assert_eq!(seen.insert(x, c), None, "{x} is in two continents");
            }
        }
        // 249 ISO 3166-1 codes less XK-style extras: guard against a dropped or duplicated block
        assert_eq!(seen.len(), 249, "{}", seen.len());
        assert_eq!(continent_of("IN"), Some("AS"));
        assert_eq!(continent_of("US"), Some("NA"));
        assert_eq!(continent_of("ZZ"), None);
    }
    #[test]
    fn composite_groups_join_their_parts() {
        let am = builtin("AMERICAS").unwrap();
        assert!(am.contains(&"US") && am.contains(&"BR") && !am.contains(&"IN"));
        assert_eq!(builtin("EU").unwrap().len(), 27);
        assert!(builtin("EEA").unwrap().contains(&"NO"));
        assert!(builtin("nope").is_none());
    }
    #[test]
    fn any_spelling_of_a_region_meets_any_other() {
        let mut g = Geo::default();
        for a in ["asia-south-1", "Mumbai", "BOM", "Asia/Mumbai"] {
            g.aliases
                .insert(a.to_ascii_uppercase(), "asia-south-1".into());
        }
        for a in ["mumbai", "bom", "ASIA/MUMBAI", " Asia-South-1 "] {
            assert_eq!(g.canon(a), "asia-south-1", "{a}");
        }
        assert_eq!(g.canon("us-ca"), "US-CA");
    }
    #[test]
    fn groups_resolve_built_in_then_custom_and_unknown_is_unknown() {
        let mut g = Geo::default();
        g.groups
            .insert("NORDICS".into(), vec!["SE".into(), "NO".into()]);
        assert_eq!(g.in_group("EU", "SE"), Some(true));
        assert_eq!(g.in_group("NORDICS", "NO"), Some(true));
        assert_eq!(g.in_group("NORDICS", "DE"), Some(false));
        assert_eq!(g.in_group("GONE", "DE"), None);
    }
    #[test]
    fn alias_lists_are_cleaned() {
        let a =
            |v: &[&str]| clean_aliases("r", &v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(
            a(&["Mumbai", "mumbai", " BOM ", "R", ""]).unwrap(),
            ["Mumbai", "BOM"]
        );
        assert!(a(&["has space"]).is_err());
        assert!(a(&["Asia/Mumbai"]).is_ok());
    }
    #[tokio::test]
    async fn aliases_are_unique_across_regions_and_groups_must_exist() {
        let d = libsql::Builder::new_local(":memory:")
            .build()
            .await
            .unwrap();
        let c = d.connect().unwrap();
        c.execute_batch(include_str!("../migrations/0019_geo.sql"))
            .await
            .unwrap();
        for (n, a) in [("asia-south-1", "Mumbai"), ("eu-west-1", "Dublin")] {
            c.execute(
                "INSERT INTO regions(name, created_at) VALUES (?1, 'x')",
                params![n],
            )
            .await
            .unwrap();
            store_aliases(&c, n, &[a.to_string()]).await.unwrap();
        }
        // another region's alias or name, in any case, is taken; one's own is not
        assert_eq!(
            clash(&c, "MUMBAI", "").await.unwrap().as_deref(),
            Some("asia-south-1")
        );
        assert_eq!(
            clash(&c, "EU-WEST-1", "").await.unwrap().as_deref(),
            Some("eu-west-1")
        );
        assert!(clash(&c, "Mumbai", "asia-south-1").await.unwrap().is_none());
        assert!(
            store_aliases(&c, "eu-west-1", &["mumbai".into()])
                .await
                .is_err()
        );
        c.execute(
            "INSERT INTO country_groups VALUES ('NORDICS', '', '[\"SE\"]', NULL, 'x', 'x')",
            (),
        )
        .await
        .unwrap();
        let ok = ["EU".to_string(), "NORDICS".to_string()];
        assert!(check_groups(&c, ok.iter()).await.is_ok());
        assert!(check_groups(&c, ["NOPE".to_string()].iter()).await.is_err());
    }
}
