//! A small, forgiving ADIF (.adi) reader and per-entity statistics.

use std::collections::{BTreeSet, HashMap};

use crate::data::Entity;
use crate::prefix::PrefixTable;

/// DXCC award mode groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModeClass {
    Cw,
    Phone,
    #[default]
    Data,
}

impl ModeClass {
    /// ADIF MODE -> group: CW; voice modes (SSB, AM, FM, digital voice) are phone;
    /// everything else (FT8, RTTY, PSK, JT65 ...) is data.
    pub fn of(mode: &str) -> Option<ModeClass> {
        let m = mode.trim().to_ascii_uppercase();
        match m.as_str() {
            "" => None,
            "CW" => Some(ModeClass::Cw),
            "SSB" | "USB" | "LSB" | "AM" | "FM" | "PHONE" | "DIGITALVOICE" | "DSTAR" | "C4FM" | "DMR" | "FREEDV"
            | "M17" => Some(ModeClass::Phone),
            _ => Some(ModeClass::Data),
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Default)]
pub struct Qso {
    pub band: String,
    pub mode: String,
    pub date: String,
    /// Confirmed in a way that counts for DXCC (LoTW or paper QSL).
    pub confirmed: bool,
    /// Made through the QO-100 (Es'hail-2) satellite.
    pub qo100: bool,
}

#[derive(Debug, Clone, Default)]
pub struct EntityStats {
    pub qsos: u32,
    pub confirmed: bool,
    pub bands: BTreeSet<String>,
    pub modes: BTreeSet<String>,
    pub first: String,
    pub last: String,
}

#[derive(Debug, Default)]
pub struct Log {
    pub qsos: Vec<Qso>,
    pub stats: HashMap<usize, EntityStats>,
    /// The same per mode group (index: `ModeClass::index`).
    pub by_mode: [HashMap<usize, EntityStats>; 3],
    /// The same, counting only QSOs made through QO-100.
    pub qo100: HashMap<usize, EntityStats>,
    /// QSOs whose entity could not be found (deleted entities, bad calls ...).
    pub unknown: usize,
}

/// Splits an ADIF text into records of (lower-case field name, value).
pub fn parse_records(text: &str) -> Vec<HashMap<String, String>> {
    let b = text.as_bytes();
    let mut i = 0;
    // skip the header, if there is one
    if !text.trim_start().starts_with('<') {
        if let Some(p) = find_ci(b, 0, b"<eoh>") {
            i = p + 5;
        }
    }
    let mut out = Vec::new();
    let mut cur = HashMap::new();
    while let Some(lt) = b[i..].iter().position(|&c| c == b'<').map(|p| p + i) {
        let Some(gt) = b[lt..].iter().position(|&c| c == b'>').map(|p| p + lt) else { break };
        let tag = &text[lt + 1..gt];
        let mut it = tag.split(':');
        let name = it.next().unwrap_or("").trim().to_ascii_lowercase();
        let len: Option<usize> = it.next().and_then(|s| s.trim().parse().ok());
        i = gt + 1;
        match (name.as_str(), len) {
            ("eor", _) => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            ("eoh", _) => cur.clear(),
            (_, Some(n)) => {
                // ADIF lengths are in bytes; stay on a char boundary for non-ASCII logs
                let mut end = (i + n).min(b.len());
                while !text.is_char_boundary(end) {
                    end += 1;
                }
                cur.insert(name, text[i..end].to_string());
                i = end;
            }
            _ => {}
        }
    }
    out
}

fn find_ci(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay[from..]
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(needle))
        .map(|p| p + from)
}

pub fn load(path: &str, entities: &[Entity], table: &PrefixTable) -> std::io::Result<Log> {
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(build(&text, entities, table))
}

pub fn build(text: &str, entities: &[Entity], table: &PrefixTable) -> Log {
    let mut log = Log::default();
    for r in parse_records(text) {
        let get = |k: &str| r.get(k).map(|s| s.trim().to_string()).unwrap_or_default();
        let call = get("call").to_ascii_uppercase();
        if call.is_empty() {
            continue;
        }
        let entity = match get("dxcc").parse::<u16>() {
            // 0 = no DXCC entity (/MM etc.); deleted entities are not in the list
            Ok(0) => None,
            Ok(n) => entities.iter().position(|e| e.adif == n),
            Err(_) => table.lookup(&call),
        };
        let yes = |k: &str| matches!(get(k).to_ascii_uppercase().as_str(), "Y" | "V");
        let q = Qso {
            band: get("band").to_ascii_lowercase(),
            mode: get("mode").to_ascii_uppercase(),
            date: get("qso_date"),
            confirmed: yes("lotw_qsl_rcvd") || yes("qsl_rcvd"),
            qo100: is_qo100(&get("sat_name"), &get("prop_mode"), &get("band")),
        };
        match entity {
            Some(i) => {
                add(log.stats.entry(i).or_default(), &q);
                if let Some(c) = ModeClass::of(&q.mode) {
                    add(log.by_mode[c.index()].entry(i).or_default(), &q);
                }
                if q.qo100 {
                    add(log.qo100.entry(i).or_default(), &q);
                }
            }
            None => log.unknown += 1,
        }
        log.qsos.push(q);
    }
    log
}

/// QO-100 QSOs: SAT_NAME "QO-100" (or "Es'hail-2"); a satellite QSO on 13 cm
/// without a satellite name is a QO-100 uplink too.
fn is_qo100(sat: &str, prop: &str, band: &str) -> bool {
    let s: String = sat.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_uppercase();
    s == "QO100" || s.starts_with("ESHAIL") || (s.is_empty() && prop.eq_ignore_ascii_case("SAT") && band.eq_ignore_ascii_case("13cm"))
}

fn add(s: &mut EntityStats, q: &Qso) {
    s.qsos += 1;
    s.confirmed |= q.confirmed;
    if !q.band.is_empty() {
        s.bands.insert(q.band.clone());
    }
    if !q.mode.is_empty() {
        s.modes.insert(q.mode.clone());
    }
    if !q.date.is_empty() {
        if s.first.is_empty() || q.date < s.first {
            s.first = q.date.clone();
        }
        if q.date > s.last {
            s.last = q.date.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::load_entities;

    #[test]
    fn parses_and_counts() {
        let e = load_entities();
        let t = PrefixTable::new(&e);
        let text = "Exported by test <ADIF_VER:5>3.1.4 <EOH>\n\
            <CALL:6>DL1ABC <BAND:3>20m <MODE:2>CW <QSO_DATE:8>20240101 <LOTW_QSL_RCVD:1>Y <EOR>\n\
            <call:5>K1ABC <band:3>40M <mode:3>FT8 <qso_date:8>20250505 <dxcc:3>291 <eor>\n\
            <CALL:6>DL2XYZ <BAND:3>15m <MODE:3>SSB <QSO_DATE:8>20230303 <EOR>";
        let log = build(text, &e, &t);
        assert_eq!(log.qsos.len(), 3);
        let dl = e.iter().position(|x| x.prefix == "DL").unwrap();
        let k = e.iter().position(|x| x.prefix == "K").unwrap();
        let s = &log.stats[&dl];
        assert_eq!(s.qsos, 2);
        assert!(s.confirmed);
        assert_eq!(s.first, "20230303");
        assert!(!log.stats[&k].confirmed);
        assert!(log.stats[&k].bands.contains("40m"));
        assert!(log.qo100.is_empty());
        let (cw, ph, dg) = (&log.by_mode[0], &log.by_mode[1], &log.by_mode[2]);
        assert!(cw[&dl].confirmed && !ph[&dl].confirmed && ph[&dl].qsos == 1);
        assert!(dg[&k].qsos == 1 && !cw.contains_key(&k));
    }

    #[test]
    fn mode_groups() {
        assert_eq!(ModeClass::of("cw"), Some(ModeClass::Cw));
        assert_eq!(ModeClass::of("SSB"), Some(ModeClass::Phone));
        assert_eq!(ModeClass::of("FM"), Some(ModeClass::Phone));
        assert_eq!(ModeClass::of("FT8"), Some(ModeClass::Data));
        assert_eq!(ModeClass::of("RTTY"), Some(ModeClass::Data));
        assert_eq!(ModeClass::of(""), None);
    }

    #[test]
    fn qo100_qsos() {
        let e = load_entities();
        let t = PrefixTable::new(&e);
        let text = "<CALL:5>TA1XX <BAND:4>13cm <MODE:3>SSB <QSO_DATE:8>20240101 <PROP_MODE:3>SAT <SAT_NAME:6>QO-100 <EOR>
            <CALL:6>DL1ABC <BAND:4>13cm <MODE:3>FT8 <QSO_DATE:8>20240102 <PROP_MODE:3>SAT <LOTW_QSL_RCVD:1>Y <EOR>
            <CALL:6>DL2XYZ <BAND:3>20m <MODE:2>CW <QSO_DATE:8>20240103 <EOR>
            <CALL:5>F4ABC <BAND:2>2m <MODE:2>FM <QSO_DATE:8>20240104 <PROP_MODE:3>SAT <SAT_NAME:5>SO-50 <EOR>";
        let log = build(text, &e, &t);
        let dl = e.iter().position(|x| x.prefix == "DL").unwrap();
        let f = e.iter().position(|x| x.prefix == "F").unwrap();
        assert_eq!(log.qo100.len(), 2);
        assert_eq!(log.qo100[&dl].qsos, 1);
        assert!(log.qo100[&dl].confirmed);
        assert!(!log.qo100.contains_key(&f));
        assert_eq!(log.stats[&dl].qsos, 2);
    }
}
