//! Built-in data: the 340 DXCC entities (from AD1C's cty.csv) and the world
//! map (Natural Earth country polygons, each tagged with a DXCC entity).
//! Both files are produced by `tools/build_data.py`.

use std::collections::HashMap;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Entity {
    /// ADIF / ARRL DXCC entity number.
    pub adif: u16,
    pub prefix: String,
    pub name: String,
    pub continent: String,
    pub cq: u8,
    pub itu: u8,
    pub lat: f32,
    pub lon: f32,
    pub utc_offset: f32,
    pub prefixes: Vec<String>,
}

/// Folder for the settings file and the Club Log cache: `DXCC_EXPLORER_DATA` if
/// set (a portable copy, or a separate test profile), else the system's place
/// (%APPDATA%\dxcc-explorer\data on Windows, ~/.local/share/dxcc-explorer on Linux).
pub fn storage_dir() -> Option<std::path::PathBuf> {
    match std::env::var_os("DXCC_EXPLORER_DATA") {
        Some(d) if !d.is_empty() => Some(std::path::PathBuf::from(d)),
        _ => eframe::storage_dir("dxcc-explorer"),
    }
}

pub fn load_entities() -> Vec<Entity> {
    let mut v: Vec<Entity> =
        serde_json::from_str(include_str!("../data/entities.json")).expect("entities.json");
    v.sort_by(|a, b| a.prefix.cmp(&b.prefix));
    v
}

/// A Wikipedia article summary (text is CC BY-SA 4.0).
#[derive(Debug, Clone, Deserialize)]
pub struct Article {
    pub title: String,
    pub text: String,
    pub url: String,
    /// Translated by this project from the English article (`url` points to it).
    #[serde(default)]
    pub translated: bool,
}

/// Facts from Wikipedia/Wikidata for one entity, keyed by language code.
/// Produced by `tools/fetch_wiki.py`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Wiki {
    pub qid: Option<String>,
    /// Entity name per language (Wikidata labels, CC0).
    pub names: HashMap<String, String>,
    /// Article summary per language.
    pub articles: HashMap<String, Article>,
}

/// Wikipedia data for every entity, in the same order as `entities`.
pub fn load_wiki(entities: &[Entity]) -> Vec<Wiki> {
    let mut all: HashMap<String, Wiki> =
        serde_json::from_str(include_str!("../data/summaries.json")).unwrap_or_default();
    entities.iter().map(|e| all.remove(&e.adif.to_string()).unwrap_or_default()).collect()
}

/// A flag from Wikimedia Commons: PNG bytes plus what the credits need.
pub struct Flag {
    pub png: &'static [u8],
    /// Commons file page.
    pub page: String,
    pub license: String,
}

#[derive(Deserialize)]
struct FlagMeta {
    page: String,
    license: String,
}

/// Flags in entity order; `None` where there is none (disputed areas).
pub fn load_flags(entities: &[Entity]) -> Vec<Option<Flag>> {
    let bytes: &'static [u8] = include_bytes!("../data/flags.bin");
    let mut meta: HashMap<String, FlagMeta> =
        serde_json::from_str(include_str!("../data/flags.json")).unwrap_or_default();
    let mut by_adif = HashMap::new();
    if bytes.len() >= 8 && &bytes[..4] == b"FLG1" {
        let n = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let mut pos = 8;
        for _ in 0..n {
            let adif = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
            let len = u32::from_le_bytes(bytes[pos + 2..pos + 6].try_into().unwrap()) as usize;
            pos += 6;
            by_adif.insert(adif, &bytes[pos..pos + len]);
            pos += len;
        }
    }
    entities
        .iter()
        .map(|e| {
            let png = by_adif.get(&e.adif)?;
            let m = meta.remove(&e.adif.to_string())?;
            Some(Flag { png, page: m.page, license: m.license })
        })
        .collect()
}

/// One entity of the QO-100 Dx Club DXCC list (`tools/fetch_qo100.py`).
#[derive(Debug, Clone, Deserialize)]
pub struct Qo100Entry {
    pub adif: u16,
    /// Somebody has made a QSO with this entity through QO-100.
    pub contacted: bool,
    /// First / last QSO through the satellite (YYYY-MM-DD), empty if none yet.
    #[serde(default)]
    pub first: String,
    #[serde(default)]
    pub last: String,
}

#[derive(Deserialize)]
struct Qo100File {
    source: String,
    fetched: String,
    entities: Vec<Qo100Entry>,
}

/// The DXCC entities that can be reached through QO-100, in entity order.
pub struct Qo100 {
    pub source: String,
    pub fetched: String,
    pub by_entity: Vec<Option<Qo100Entry>>,
    pub count: usize,
}

pub fn load_qo100(entities: &[Entity]) -> Qo100 {
    let f: Qo100File = serde_json::from_str(include_str!("../data/qo100.json")).expect("qo100.json");
    let mut by_adif: HashMap<u16, Qo100Entry> = f.entities.into_iter().map(|e| (e.adif, e)).collect();
    let by_entity: Vec<Option<Qo100Entry>> = entities.iter().map(|e| by_adif.remove(&e.adif)).collect();
    let count = by_entity.iter().flatten().count();
    Qo100 { source: f.source, fetched: f.fetched, by_entity, count }
}

/// Decodes a PNG into (width, height, RGBA bytes).
pub fn decode_png(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let px = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => px.to_vec(),
        png::ColorType::Rgb => px.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => px.chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None, // expanded by normalize_to_color8
    };
    (rgba.len() == w * h * 4).then_some((w, h, rgba))
}

/// One filled polygon of the map, already triangulated.
pub struct MapPoly {
    /// Index into the entity list, if the polygon belongs to a DXCC entity.
    pub entity: Option<usize>,
    /// Vertices as (lon, lat).
    pub verts: Vec<[f32; 2]>,
    pub tris: Vec<u32>,
    /// Ring boundaries inside `verts` (outer ring first, then holes).
    pub rings: Vec<std::ops::Range<usize>>,
    pub min: [f32; 2],
    pub max: [f32; 2],
}

impl MapPoly {
    pub fn contains(&self, lon: f32, lat: f32) -> bool {
        if lon < self.min[0] || lon > self.max[0] || lat < self.min[1] || lat > self.max[1] {
            return false;
        }
        let mut inside = false;
        for r in &self.rings {
            let ring = &self.verts[r.clone()];
            let n = ring.len();
            let mut j = n - 1;
            for i in 0..n {
                let (xi, yi) = (ring[i][0], ring[i][1]);
                let (xj, yj) = (ring[j][0], ring[j][1]);
                if (yi > lat) != (yj > lat) && lon < (xj - xi) * (lat - yi) / (yj - yi) + xi {
                    inside = !inside;
                }
                j = i;
            }
        }
        inside
    }
}

pub fn load_world(entities: &[Entity]) -> Vec<MapPoly> {
    let bytes: &[u8] = include_bytes!("../data/world.bin");
    assert_eq!(&bytes[..4], b"DXW1");
    let mut pos = 4;
    let u16_ = |p: &mut usize| {
        let v = u16::from_le_bytes([bytes[*p], bytes[*p + 1]]);
        *p += 2;
        v
    };
    let rd32 = |p: &mut usize| {
        let v = [bytes[*p], bytes[*p + 1], bytes[*p + 2], bytes[*p + 3]];
        *p += 4;
        v
    };
    let count = u32::from_le_bytes(rd32(&mut pos)) as usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let dxcc = u16_(&mut pos);
        let nrings = u16_(&mut pos) as usize;
        let mut verts = Vec::new();
        let mut rings = Vec::with_capacity(nrings);
        let mut hole_idx = Vec::new();
        for r in 0..nrings {
            let n = u32::from_le_bytes(rd32(&mut pos)) as usize;
            let start = verts.len();
            if r > 0 {
                hole_idx.push(start);
            }
            for _ in 0..n {
                let x = f32::from_le_bytes(rd32(&mut pos));
                let y = f32::from_le_bytes(rd32(&mut pos));
                verts.push([x, y]);
            }
            rings.push(start..verts.len());
        }
        let flat: Vec<f64> = verts.iter().flat_map(|v| [v[0] as f64, v[1] as f64]).collect();
        let tris = earcutr::earcut(&flat, &hole_idx, 2)
            .unwrap_or_default()
            .into_iter()
            .map(|i| i as u32)
            .collect();
        let mut min = [f32::MAX; 2];
        let mut max = [f32::MIN; 2];
        for v in &verts {
            for k in 0..2 {
                min[k] = min[k].min(v[k]);
                max[k] = max[k].max(v[k]);
            }
        }
        let entity = if dxcc == 0 { None } else { entities.iter().position(|e| e.adif == dxcc) };
        out.push(MapPoly { entity, verts, tris, rings, min, max });
    }
    out
}

/// Maidenhead locator (4 or 6 characters) to the centre of the square.
pub fn locator_to_latlon(loc: &str) -> Option<(f32, f32)> {
    let c: Vec<char> = loc.trim().to_ascii_uppercase().chars().collect();
    if c.len() < 4 {
        return None;
    }
    let f = |ch: char, base: char, max: u32| -> Option<f32> {
        let d = (ch as u32).checked_sub(base as u32)?;
        (d < max).then_some(d as f32)
    };
    let mut lon = f(c[0], 'A', 18)? * 20.0 - 180.0 + f(c[2], '0', 10)? * 2.0;
    let mut lat = f(c[1], 'A', 18)? * 10.0 - 90.0 + f(c[3], '0', 10)?;
    if c.len() >= 6 {
        lon += f(c[4], 'A', 24)? * (2.0 / 24.0) + 1.0 / 24.0;
        lat += f(c[5], 'A', 24)? * (1.0 / 24.0) + 0.5 / 24.0;
    } else {
        lon += 1.0;
        lat += 0.5;
    }
    Some((lat, lon))
}

/// Great-circle distance (km) and initial bearing (degrees).
pub fn distance_bearing(from: (f32, f32), to: (f32, f32)) -> (f32, f32) {
    let (la1, lo1) = (from.0.to_radians() as f64, from.1.to_radians() as f64);
    let (la2, lo2) = (to.0.to_radians() as f64, to.1.to_radians() as f64);
    let dlo = lo2 - lo1;
    let h = ((la2 - la1) / 2.0).sin().powi(2) + la1.cos() * la2.cos() * (dlo / 2.0).sin().powi(2);
    let d = 2.0 * 6371.0 * h.sqrt().min(1.0).asin();
    let y = dlo.sin() * la2.cos();
    let x = la1.cos() * la2.sin() - la1.sin() * la2.cos() * dlo.cos();
    let b = (y.atan2(x).to_degrees() + 360.0) % 360.0;
    (d as f32, b as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_and_world_load() {
        let e = load_entities();
        assert_eq!(e.len(), 340);
        let w = load_world(&e);
        assert!(w.len() > 1000);
        assert!(w.iter().filter(|p| !p.tris.is_empty()).count() > 1000);
        // Ankara is inside the polygon of Asiatic Turkey
        let ta = e.iter().position(|x| x.prefix == "TA").unwrap();
        assert!(w.iter().any(|p| p.entity == Some(ta) && p.contains(32.85, 39.93)));
    }

    #[test]
    fn wiki_summaries() {
        let e = load_entities();
        let w = load_wiki(&e);
        assert_eq!(w.len(), 340);
        assert!(w.iter().all(|x| x.articles.contains_key("en")), "every entity has an English summary");
        let ta = e.iter().position(|x| x.prefix == "TA").unwrap();
        assert_eq!(w[ta].names.get("tr").map(String::as_str), Some("Türkiye"));
        assert!(w[ta].articles["tr"].url.starts_with("https://tr.wikipedia.org/"));
    }

    #[test]
    fn qo100_list_maps() {
        let e = load_entities();
        let q = load_qo100(&e);
        assert!(q.count >= 200, "{}", q.count);
        let ta = e.iter().position(|x| x.prefix == "TA").unwrap();
        assert!(q.by_entity[ta].as_ref().is_some_and(|x| x.contacted));
        let k = e.iter().position(|x| x.prefix == "K").unwrap();
        assert!(q.by_entity[k].is_none());
    }

    #[test]
    fn flags_decode() {
        let ents = load_entities();
        let flags = load_flags(&ents);
        let n = flags.iter().filter(|f| f.is_some()).count();
        assert!(n >= 330, "{n} flags");
        for (e, f) in ents.iter().zip(&flags) {
            if let Some(f) = f {
                let (w, h, _) = decode_png(f.png).unwrap_or_else(|| panic!("flag of {}", e.prefix));
                assert!(w > 0 && h > 0);
            }
        }
        let tr = load_wiki(&ents).iter().filter(|w| w.articles.contains_key("tr")).count();
        assert_eq!(tr, ents.len());
    }

    #[test]
    fn locator() {
        let (lat, lon) = locator_to_latlon("KM47").unwrap();
        assert!((lat - 37.5).abs() < 0.01 && (lon - 29.0).abs() < 0.01);
        assert!(locator_to_latlon("ZZ99").is_none());
    }
}
