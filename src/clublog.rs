//! Club Log data: the DXCC Most Wanted ranking and yearly activity.
//!
//! Follows the Club Log REST API rules (clublog.org/support/knowledgebase/rest-api):
//! - each user's own API token, never one built into the program;
//! - a User-Agent of "product/version (CALLSIGN)" with the token owner's callsign;
//! - only the documented /api/v1 routes (no old API);
//! - fetch about once a month and cache locally;
//! - after 429 wait the whole Retry-After; never repeat a refused request
//!   (401/403/404/409/422).
//! The data is downloaded on the user's machine and cached there; it is not
//! shipped with the program.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

const API_MW: &str = "https://clublog.org/api/v1/most-wanted?mode=0&band=0&club=0";
const API_ACTIVITY: &str = "https://clublog.org/api/v1/dxcc/activity";
/// Refresh the cache when it is older than this.
pub const MAX_AGE_DAYS: u64 = 30;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClubLogData {
    /// Unix time of the download.
    pub fetched: u64,
    /// ADIF entity number -> Most Wanted place (1 = rarest).
    pub ranks: HashMap<u16, u16>,
    /// ADIF entity number -> year -> QSOs held by Club Log.
    pub activity: HashMap<u16, BTreeMap<u16, u32>>,
}

/// Fewest QSOs in a year that count as an activation; single stray
/// contacts (busted calls, pirates) stay below it.
pub const ACTIVE_YEAR_MIN_QSOS: u32 = 50;

impl ClubLogData {
    pub fn age_days(&self) -> u64 {
        now().saturating_sub(self.fetched) / 86_400
    }

    pub fn fetched_date(&self) -> String {
        civil_date(self.fetched)
    }

    /// Latest year with at least `ACTIVE_YEAR_MIN_QSOS` QSOs.
    pub fn last_active_year(&self, adif: u16) -> Option<u16> {
        self.activity.get(&adif)?.iter().rev().find(|(_, n)| **n >= ACTIVE_YEAR_MIN_QSOS).map(|(y, _)| *y)
    }
}

pub fn current_year() -> u16 {
    civil_date(now())[..4].parse().unwrap_or(2026)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Unix seconds -> "YYYY-MM-DD" (UTC).
fn civil_date(secs: u64) -> String {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn cache_path() -> Option<PathBuf> {
    eframe::storage_dir("dxcc-explorer").map(|d| d.join("clublog.json"))
}

pub fn load_cache() -> Option<ClubLogData> {
    let text = std::fs::read_to_string(cache_path()?).ok()?;
    serde_json::from_str(&text).ok()
}

fn save_cache(d: &ClubLogData) {
    if let Some(p) = cache_path() {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(d) {
            let _ = std::fs::write(p, text);
        }
    }
}

#[derive(Debug)]
pub enum FetchError {
    /// HTTP 401: the token was not accepted.
    BadToken,
    /// A final refusal (403, 404, 409, 422): do not send the request again.
    Refused(u16),
    /// HTTP 429: wait this many seconds before the next request.
    RateLimited(u64),
    Http(u16),
    Network(String),
    Format(String),
}

impl FetchError {
    /// Club Log says these must not be retried with the same token/callsign.
    pub fn is_final(&self) -> bool {
        matches!(self, FetchError::BadToken | FetchError::Refused(_))
    }
}

/// "DXCC-Explorer/0.1.0 (TA4SO)" — Club Log requires the callsign of the
/// operator whose token is used.
pub fn user_agent(callsign: &str) -> String {
    format!("DXCC-Explorer/{} ({})", env!("CARGO_PKG_VERSION"), callsign.trim().to_ascii_uppercase())
}

/// A plausible amateur callsign: letters and digits (and '/'), with at least one of each.
pub fn valid_callsign(c: &str) -> bool {
    let c = c.trim();
    (3..=15).contains(&c.len())
        && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '/')
        && c.chars().any(|ch| ch.is_ascii_digit())
        && c.chars().any(|ch| ch.is_ascii_alphabetic())
}

fn get(url: &str, token: &str, callsign: &str) -> Result<Value, FetchError> {
    let mut resp = ureq::get(url)
        .header("User-Agent", &user_agent(callsign))
        .header("Authorization", &format!("Bearer {}", token.trim()))
        .config()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|e| FetchError::Network(e.to_string()))?;
    match resp.status().as_u16() {
        200..=299 => {}
        401 => return Err(FetchError::BadToken),
        429 => {
            let wait = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(3600);
            return Err(FetchError::RateLimited(wait));
        }
        c @ (403 | 404 | 409 | 422) => return Err(FetchError::Refused(c)),
        c => return Err(FetchError::Http(c)),
    }
    let text = resp.body_mut().read_to_string().map_err(|e| FetchError::Network(e.to_string()))?;
    serde_json::from_str(&text).map_err(|e| FetchError::Format(e.to_string()))
}

fn num(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// `{"1": "344", "2": "123", ...}`, possibly wrapped in another object.
pub fn parse_ranks(v: &Value) -> Option<HashMap<u16, u16>> {
    let obj = v.as_object()?;
    let ranks: HashMap<u16, u16> = obj
        .iter()
        .filter_map(|(k, val)| Some((num(val)? as u16, k.trim().parse::<u16>().ok()?)))
        .collect();
    if ranks.len() >= 300 {
        return Some(ranks);
    }
    // look one level deeper ({"data": {...}} or similar)
    obj.values().find_map(parse_ranks)
}

/// Entity -> year -> count. The documented layout is "by ADIF entity number,
/// and within each entity by year"; field names are not documented, so this
/// accepts objects keyed by number and arrays of `{year, count}`-like items.
pub fn parse_activity(v: &Value) -> Option<HashMap<u16, BTreeMap<u16, u32>>> {
    fn years(v: &Value) -> Option<BTreeMap<u16, u32>> {
        let mut out = BTreeMap::new();
        match v {
            Value::Object(o) => {
                for (k, val) in o {
                    if let (Ok(y), Some(n)) = (k.trim().parse::<u16>(), num(val)) {
                        if (1900..=2200).contains(&y) {
                            out.insert(y, n as u32);
                        }
                    }
                }
            }
            Value::Array(a) => {
                for item in a {
                    let o = item.as_object()?;
                    let y = o.iter().find(|(k, _)| k.contains("year")).and_then(|(_, v)| num(v))?;
                    let n = o
                        .iter()
                        .find(|(k, _)| k.contains("qso") || k.contains("count") || k.contains("total"))
                        .and_then(|(_, v)| num(v))?;
                    out.insert(y as u16, n as u32);
                }
            }
            _ => return None,
        }
        (!out.is_empty()).then_some(out)
    }
    let obj = v.as_object()?;
    let map: HashMap<u16, BTreeMap<u16, u32>> = obj
        .iter()
        .filter_map(|(k, val)| Some((k.trim().parse::<u16>().ok()?, years(val)?)))
        .collect();
    if map.len() >= 100 {
        return Some(map);
    }
    obj.values().find_map(parse_activity)
}

/// What a finished download reports back.
pub struct FetchResult {
    pub data: Result<ClubLogData, FetchError>,
    /// The activity call failed (the ranking may still be fine).
    pub activity_error: Option<FetchError>,
}

/// Downloads in a background thread; poll the receiver from the UI.
/// Needs the user's own token and callsign.
pub fn fetch_in_background(token: String, callsign: String, ctx: eframe::egui::Context) -> Receiver<FetchResult> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let result = fetch(&token, &callsign);
        let _ = tx.send(result);
        ctx.request_repaint();
    });
    rx
}

fn fetch(token: &str, callsign: &str) -> FetchResult {
    let ranks = get(API_MW, token, callsign)
        .and_then(|v| parse_ranks(&v).ok_or_else(|| FetchError::Format("most wanted".into())));
    let ranks = match ranks {
        Ok(r) => r,
        Err(e) => return FetchResult { data: Err(e), activity_error: None },
    };
    let mut data = ClubLogData { fetched: now(), ranks, activity: HashMap::new() };
    let mut activity_error = None;
    match get(API_ACTIVITY, token, callsign)
        .and_then(|v| parse_activity(&v).ok_or_else(|| FetchError::Format("activity".into())))
    {
        Ok(a) => data.activity = a,
        Err(e) => {
            // keep the activity of the last good download
            data.activity = load_cache().map(|c| c.activity).unwrap_or_default();
            activity_error = Some(e);
        }
    }
    save_cache(&data);
    FetchResult { data: Ok(data), activity_error }
}

pub fn now_secs() -> u64 {
    now()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_and_activity_shapes() {
        let mut m = serde_json::Map::new();
        for i in 1..=340u16 {
            m.insert(i.to_string(), Value::String((1000 + i).to_string()));
        }
        let r = parse_ranks(&Value::Object(m.clone())).unwrap();
        assert_eq!(r[&1001], 1);
        let wrapped = serde_json::json!({ "data": Value::Object(m) });
        assert_eq!(parse_ranks(&wrapped).unwrap().len(), 340);

        let mut a = serde_json::Map::new();
        for e in 1..=200u16 {
            a.insert(e.to_string(), serde_json::json!({"2019": 10, "2023": "1200", "2024": 3}));
        }
        let act = parse_activity(&Value::Object(a)).unwrap();
        let d = ClubLogData { fetched: 0, ranks: r, activity: act };
        assert_eq!(d.last_active_year(5), Some(2023));

        let arr: serde_json::Map<String, Value> = (1..=150u16)
            .map(|e| (e.to_string(), serde_json::json!([{"year": 2020, "qsos": 99}])))
            .collect();
        assert_eq!(parse_activity(&Value::Object(arr)).unwrap()[&7][&2020], 99);
    }

    #[test]
    fn agent_and_callsign() {
        assert_eq!(user_agent(" ta4so "), format!("DXCC-Explorer/{} (TA4SO)", env!("CARGO_PKG_VERSION")));
        assert!(valid_callsign("TA4SO"));
        assert!(valid_callsign("VP8/G3XYZ"));
        assert!(!valid_callsign("TA"));
        assert!(!valid_callsign("HELLO"));
        assert!(!valid_callsign("TA4 SO"));
    }

    #[test]
    fn dates() {
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(1_796_342_400), "2026-12-04");
        assert_eq!(civil_date(1_796_256_000), "2026-12-03");
    }
}
