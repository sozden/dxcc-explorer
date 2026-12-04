//! Main window: entity list (left), map (centre), entity card (right).

use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::adif::{self, EntityStats, Log, ModeClass};
use crate::clublog::{self, ClubLogData, FetchError, FetchResult};
use crate::secrets;
use crate::data::{self, Entity, Flag, MapPoly, Wiki};
use crate::i18n::I18n;
use crate::map::{MapInput, MapView};
use crate::prefix::PrefixTable;
use crate::theme::{self, Palette, ThemeId, mix};
use crate::widgets;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Layer {
    #[default]
    Status,
    Continent,
    Cq,
    MostWanted,
    Qo100,
}

/// Mode group shown on the "My status" layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StatusMode {
    #[default]
    All,
    Cw,
    Phone,
    Data,
}

impl StatusMode {
    fn class(self) -> Option<ModeClass> {
        match self {
            StatusMode::All => None,
            StatusMode::Cw => Some(ModeClass::Cw),
            StatusMode::Phone => Some(ModeClass::Phone),
            StatusMode::Data => Some(ModeClass::Data),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ListSort {
    #[default]
    Prefix,
    Rank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ListFilter {
    #[default]
    All,
    Needed,
    Worked,
    Confirmed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    theme: ThemeId,
    language: String,
    locator: String,
    adif_path: String,
    layer: Layer,
    filter: ListFilter,
    sort: ListSort,
    status_mode: StatusMode,
    /// Only read, to move a token saved by an older version into the
    /// system credential store; never written back to the settings file.
    #[serde(skip_serializing)]
    clublog_token: String,
    /// The user's callsign; Club Log requires it in the User-Agent.
    callsign: String,
    /// Unix time before which Club Log must not be called (after HTTP 429).
    clublog_blocked_until: u64,
    /// Club Log refused the request finally (401/403/404/409/422); do not send
    /// it again until the callsign or token changes.
    clublog_refused: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeId::Amber,
            language: "en".into(),
            locator: String::new(),
            adif_path: String::new(),
            layer: Layer::Status,
            filter: ListFilter::All,
            sort: ListSort::Prefix,
            status_mode: StatusMode::All,
            clublog_token: String::new(),
            callsign: String::new(),
            clublog_blocked_until: 0,
            clublog_refused: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Confirmed,
    Worked,
    Needed,
}

pub struct App {
    entities: Vec<Entity>,
    world: Vec<MapPoly>,
    wiki: Vec<Wiki>,
    /// Entity names in the current language.
    names: Vec<String>,
    extent: Vec<f32>,
    table: PrefixTable,
    i18n: I18n,
    settings: Settings,
    pal: Palette,
    map: MapView,
    selected: Option<usize>,
    search: String,
    log: Option<Log>,
    message: String,
    show_about: bool,
    show_settings: bool,
    clublog: Option<ClubLogData>,
    clublog_rx: Option<std::sync::mpsc::Receiver<FetchResult>>,
    clublog_msg: String,
    /// The user's own Club Log API token, kept in the OS credential store.
    token: String,
    flags: Vec<Option<Flag>>,
    /// Flag textures, made the first time an entity's card is shown.
    flag_tex: HashMap<usize, Option<egui::TextureHandle>>,
    /// Entities reachable through QO-100 (QO-100 Dx Club list).
    qo100: data::Qo100,
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        let settings: Settings =
            cc.storage.and_then(|s| eframe::get_value(s, eframe::APP_KEY)).unwrap_or_default();
        let entities = data::load_entities();
        let world = data::load_world(&entities);
        let mut extent = vec![0.0f32; entities.len()];
        for p in &world {
            if let Some(e) = p.entity {
                extent[e] = extent[e].max((p.max[0] - p.min[0]).max(p.max[1] - p.min[1]));
            }
        }
        let table = PrefixTable::new(&entities);
        let pal = theme::palette(settings.theme);
        theme::apply(&cc.egui_ctx, &pal);
        theme::apply_fonts(&cc.egui_ctx);
        let i18n = I18n::new(&settings.language);
        let wiki = data::load_wiki(&entities);
        let mut app = Self {
            names: Vec::new(),
            wiki,
            entities,
            world,
            extent,
            table,
            i18n,
            settings,
            pal,
            map: MapView::default(),
            selected: None,
            search: String::new(),
            log: None,
            message: String::new(),
            show_about: false,
            show_settings: false,
            clublog: clublog::load_cache(),
            clublog_rx: None,
            clublog_msg: String::new(),
            token: secrets::load().unwrap_or_default(),
            flags: Vec::new(),
            flag_tex: HashMap::new(),
            qo100: data::Qo100 { source: String::new(), fetched: String::new(), by_entity: Vec::new(), count: 0 },
        };
        app.qo100 = data::load_qo100(&app.entities);
        app.flags = data::load_flags(&app.entities);
        // move a token from an older settings file into the credential store
        let old = std::mem::take(&mut app.settings.clublog_token);
        let old = old.trim();
        if !old.is_empty() {
            if let Err(e) = secrets::save(old) {
                app.clublog_msg = app.i18n.f("clublog.token_store_error", &[("err", e)]);
            }
            app.token = old.to_string();
        }
        if app.can_fetch().is_ok() && app.clublog.as_ref().is_none_or(|d| d.age_days() >= clublog::MAX_AGE_DAYS) {
            app.start_clublog_fetch(&cc.egui_ctx);
        }
        app.refresh_names();
        // an ADIF file given on the command line (or dropped on the exe) wins
        let path = std::env::args().nth(1).unwrap_or_else(|| app.settings.adif_path.clone());
        if !path.is_empty() {
            app.load_log(&path);
        }
        app
    }

    /// Uses the Wikidata name of the current language where there is one;
    /// English keeps the DXCC list names.
    fn refresh_names(&mut self) {
        let lang = self.i18n.code().to_string();
        self.names = self
            .entities
            .iter()
            .zip(&self.wiki)
            .map(|(e, w)| if lang == "en" { None } else { w.names.get(&lang).cloned() }.unwrap_or_else(|| e.name.clone()))
            .collect();
    }

    /// Whether Club Log may be called now; the error is the reason shown to the user.
    fn can_fetch(&self) -> Result<(), String> {
        if self.token.trim().is_empty() || !clublog::valid_callsign(&self.settings.callsign) {
            return Err(self.i18n.t("clublog.need_setup").to_string());
        }
        if self.settings.clublog_refused {
            return Err(self.i18n.t("clublog.refused_wait").to_string());
        }
        let now = clublog::now_secs();
        if now < self.settings.clublog_blocked_until {
            let mins = (self.settings.clublog_blocked_until - now).div_ceil(60);
            return Err(self.i18n.f("clublog.rate_limited", &[("min", mins.to_string())]));
        }
        Ok(())
    }

    fn start_clublog_fetch(&mut self, ctx: &egui::Context) {
        if self.clublog_rx.is_some() {
            return;
        }
        if let Err(why) = self.can_fetch() {
            self.clublog_msg = why;
            return;
        }
        self.clublog_msg = self.i18n.t("clublog.updating").to_string();
        self.clublog_rx = Some(clublog::fetch_in_background(
            self.token.trim().to_string(),
            self.settings.callsign.trim().to_ascii_uppercase(),
            ctx.clone(),
        ));
    }

    /// Records what Club Log said so the same request is not repeated.
    fn note_clublog_error(&mut self, e: &FetchError) {
        if e.is_final() {
            self.settings.clublog_refused = true;
        }
        if let FetchError::RateLimited(w) = e {
            self.settings.clublog_blocked_until = clublog::now_secs() + w;
        }
    }

    fn poll_clublog(&mut self) {
        let Some(rx) = &self.clublog_rx else { return };
        let Ok(res) = rx.try_recv() else { return };
        self.clublog_rx = None;
        if let Err(e) = &res.data {
            self.note_clublog_error(e);
        }
        if let Some(e) = &res.activity_error {
            self.note_clublog_error(e);
        }
        let err_text = |e: &FetchError| match e {
            FetchError::BadToken => self.i18n.t("clublog.bad_token").to_string(),
            FetchError::Refused(c) => self.i18n.f("clublog.refused", &[("code", c.to_string())]),
            FetchError::RateLimited(w) => self.i18n.f("clublog.rate_limited", &[("min", w.div_ceil(60).to_string())]),
            FetchError::Http(c) => format!("HTTP {c}"),
            FetchError::Network(s) | FetchError::Format(s) => s.clone(),
        };
        match res.data {
            Ok(d) => {
                self.clublog_msg = self.i18n.f("clublog.updated", &[("date", d.fetched_date())]);
                if let Some(e) = &res.activity_error {
                    let msg = match e {
                        FetchError::BadToken | FetchError::Refused(_) | FetchError::RateLimited(_) => err_text(e),
                        _ => self.i18n.f("clublog.activity_error", &[("err", err_text(e))]),
                    };
                    self.clublog_msg = format!("{} — {}", self.clublog_msg, msg);
                }
                self.clublog = Some(d);
            }
            Err(e) => {
                self.clublog_msg = match e {
                    FetchError::BadToken | FetchError::Refused(_) | FetchError::RateLimited(_) => err_text(&e),
                    _ => self.i18n.f("clublog.error", &[("err", err_text(&e))]),
                };
            }
        }
    }

    fn rank(&self, i: usize) -> Option<u16> {
        self.clublog.as_ref()?.ranks.get(&self.entities[i].adif).copied()
    }

    fn load_log(&mut self, path: &str) {
        let file = std::path::Path::new(path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        match adif::load(path, &self.entities, &self.table) {
            Ok(log) => {
                self.log = Some(log);
                self.settings.adif_path = path.to_string();
                self.message = self.i18n.f("bar.loaded", &[("file", file)]);
            }
            Err(err) => {
                self.message = self.i18n.f("bar.load_error", &[("file", file), ("err", err.to_string())]);
            }
        }
    }

    /// Status for the current layer: on the QO-100 layer only QO-100 QSOs
    /// count, and entities outside the QO-100 list have none.
    fn status(&self, i: usize) -> Option<Status> {
        if self.settings.layer == Layer::Qo100 { self.qo_status(i) } else { self.log_status(i) }
    }

    fn qo_status(&self, i: usize) -> Option<Status> {
        self.qo100.by_entity[i].as_ref()?;
        let log = self.log.as_ref()?;
        Some(match log.qo100.get(&i) {
            Some(s) if s.confirmed => Status::Confirmed,
            Some(_) => Status::Worked,
            None => Status::Needed,
        })
    }

    /// Per-entity statistics of the log for the chosen mode group.
    fn mode_stats<'a>(&self, log: &'a Log) -> &'a HashMap<usize, EntityStats> {
        match self.settings.status_mode.class() {
            Some(c) => &log.by_mode[c.index()],
            None => &log.stats,
        }
    }

    fn log_status(&self, i: usize) -> Option<Status> {
        let log = self.log.as_ref()?;
        Some(match self.mode_stats(log).get(&i) {
            Some(s) if s.confirmed => Status::Confirmed,
            Some(_) => Status::Worked,
            None => Status::Needed,
        })
    }

    fn status_color(&self, s: Status) -> Color32 {
        match s {
            Status::Confirmed => self.pal.confirmed,
            Status::Worked => self.pal.worked,
            Status::Needed => self.pal.needed,
        }
    }

    fn status_key(s: Status) -> &'static str {
        match s {
            Status::Confirmed => "status.confirmed",
            Status::Worked => "status.worked",
            Status::Needed => "status.needed",
        }
    }

    fn layer_hue(&self, i: usize) -> Option<Color32> {
        let e = &self.entities[i];
        match self.settings.layer {
            Layer::Status => self.status(i).map(|s| self.status_color(s)),
            Layer::Continent => Some(match e.continent.as_str() {
                "EU" => Color32::from_rgb(0x4c, 0x8b, 0xf5),
                "AS" => Color32::from_rgb(0xe0, 0x5d, 0x5d),
                "AF" => Color32::from_rgb(0xe3, 0xa0, 0x08),
                "NA" => Color32::from_rgb(0x3f, 0xb9, 0x50),
                "SA" => Color32::from_rgb(0xa3, 0x71, 0xf7),
                "OC" => Color32::from_rgb(0x1f, 0xb5, 0xb0),
                _ => Color32::from_rgb(0x9a, 0xa4, 0xb0),
            }),
            Layer::MostWanted => self.rank(i).map(|r| {
                // rarest = hottest
                let t = 1.0 - (r as f32 - 1.0) / 339.0;
                mix(mix(self.pal.land, self.pal.dim, 0.35), self.pal.needed, t.powf(1.6))
            }),
            Layer::Cq => {
                let h = (e.cq as f32 * 0.618_034).fract();
                Some(egui::ecolor::Hsva::new(h, 0.55, 0.85, 1.0).into())
            }
            Layer::Qo100 => {
                let q = self.qo100.by_entity[i].as_ref()?;
                Some(match self.qo_status(i) {
                    Some(s) => self.status_color(s),
                    // no log: what the club list says
                    None if q.contacted => self.pal.accent,
                    None => self.pal.needed,
                })
            }
        }
    }

    fn colors(&self) -> (Vec<Color32>, Vec<Option<Color32>>) {
        let p = &self.pal;
        let mut fill = Vec::with_capacity(self.entities.len());
        let mut marker = Vec::with_capacity(self.entities.len());
        for i in 0..self.entities.len() {
            match self.layer_hue(i) {
                Some(h) => {
                    let t = match (self.settings.layer, self.status(i)) {
                        (Layer::Status | Layer::Qo100, Some(Status::Needed)) => 0.28,
                        (Layer::Status | Layer::Qo100, _) => 0.7,
                        (Layer::MostWanted, _) => 0.85,
                        _ => 0.45,
                    };
                    fill.push(mix(p.land, h, t));
                    marker.push(Some(h));
                }
                None => {
                    fill.push(p.land);
                    marker.push(Some(mix(p.land, p.dim, 0.8)));
                }
            }
        }
        (fill, marker)
    }

    fn select(&mut self, i: usize, fly: bool) {
        self.selected = Some(i);
        if fly {
            let e = &self.entities[i];
            // islands without a polygon get a wider view so the neighbourhood shows
            let z = match self.extent[i] {
                x if x <= 0.0 => 10.0,
                x => (260.0 / x.max(1.5)).clamp(3.0, 60.0),
            };
            self.map.fly_to(e.lon, e.lat, z);
        }
    }

    fn home(&self) -> Option<(f32, f32)> {
        data::locator_to_latlon(&self.settings.locator)
    }

    /// Indices shown in the list, in order.
    fn filtered(&self) -> Vec<usize> {
        let q = self.search.trim().to_lowercase();
        let call_hit = if q.len() >= 3 && q.chars().any(|c| c.is_ascii_digit()) { self.table.lookup(&q) } else { None };
        let mut v: Vec<usize> = (0..self.entities.len())
            .filter(|&i| {
                let e = &self.entities[i];
                let text_ok = q.is_empty()
                    || e.prefix.to_lowercase().starts_with(&q)
                    || e.name.to_lowercase().contains(&q)
                    || self.names[i].to_lowercase().contains(&q)
                    || call_hit == Some(i);
                let qo_ok = self.settings.layer != Layer::Qo100 || self.qo100.by_entity[i].is_some();
                let st = self.status(i);
                let filt_ok = match self.settings.filter {
                    ListFilter::All => true,
                    ListFilter::Needed => st == Some(Status::Needed),
                    ListFilter::Worked => matches!(st, Some(Status::Worked | Status::Confirmed)),
                    ListFilter::Confirmed => st == Some(Status::Confirmed),
                };
                text_ok && filt_ok && qo_ok
            })
            .collect();
        if self.settings.sort == ListSort::Rank {
            v.sort_by_key(|&i| self.rank(i).unwrap_or(u16::MAX));
        }
        if let Some(h) = call_hit {
            if let Some(pos) = v.iter().position(|&i| i == h) {
                v.remove(pos);
                v.insert(0, h);
            }
        }
        v
    }

    // ------------------------------------------------------------ panels

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text(self.i18n.t("toolbar.search").to_string())
                    .desired_width((ui.available_width() * 0.14).clamp(150.0, 280.0)),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Some(&first) = self.filtered().first() {
                    self.select(first, true);
                }
            }
            ui.add_space(8.0);
            let layers: Vec<(Layer, String)> = [
                (Layer::Status, "layer.status"),
                (Layer::MostWanted, "layer.mw"),
                (Layer::Continent, "layer.continent"),
                (Layer::Cq, "layer.cq"),
                (Layer::Qo100, "layer.qo100"),
            ]
            .into_iter()
            .map(|(l, k)| (l, self.i18n.t(k).to_string()))
            .collect();
            let pal = self.pal;
            widgets::segmented(ui, "layers", &pal, &layers, &mut self.settings.layer, 15.0);

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(format!("⚙ {}", self.i18n.t("toolbar.settings"))).clicked() {
                    self.show_settings = !self.show_settings;
                }

                let mut lang = self.i18n.code().to_string();
                let langs: Vec<(String, String)> =
                    self.i18n.languages().map(|(c, n)| (c.to_string(), n.to_string())).collect();
                let cur_name = langs.iter().find(|(c, _)| *c == lang).map(|(_, n)| n.clone()).unwrap_or_default();
                egui::ComboBox::from_id_salt("lang").selected_text(format!("🌐 {cur_name}")).show_ui(ui, |ui| {
                    for (c, n) in &langs {
                        ui.selectable_value(&mut lang, c.clone(), n);
                    }
                });
                if lang != self.i18n.code() {
                    self.i18n.set(&lang);
                    self.settings.language = lang;
                    self.refresh_names();
                }

                let mut th = self.settings.theme;
                egui::ComboBox::from_id_salt("theme").selected_text(format!("🎨 {}", self.i18n.t(th.key()))).show_ui(
                    ui,
                    |ui| {
                        for t in ThemeId::ALL {
                            ui.selectable_value(&mut th, t, self.i18n.t(t.key()));
                        }
                    },
                );
                if th != self.settings.theme {
                    self.settings.theme = th;
                    self.pal = theme::palette(th);
                    theme::apply(ui.ctx(), &self.pal);
                }

                if ui.button(format!("📂 {}", self.i18n.t("toolbar.load_adif"))).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("ADIF", &["adi", "adif", "ADI"]).pick_file() {
                        self.load_log(&p.to_string_lossy());
                    }
                }
                if ui.button(format!("🌍 {}", self.i18n.t("toolbar.reset_view"))).clicked() {
                    self.map.reset();
                }
            });
        });
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        if self.log.is_some() {
            let filters: Vec<(ListFilter, String)> = [
                (ListFilter::All, "list.all"),
                (ListFilter::Needed, "list.needed"),
                (ListFilter::Worked, "list.worked"),
                (ListFilter::Confirmed, "list.confirmed"),
            ]
            .into_iter()
            .map(|(f, k)| (f, self.i18n.t(k).to_string()))
            .collect();
            let pal = self.pal;
            if self.settings.layer == Layer::Status {
                let modes: Vec<(StatusMode, String)> = [
                    (StatusMode::All, "mode.all"),
                    (StatusMode::Cw, "mode.cw"),
                    (StatusMode::Phone, "mode.phone"),
                    (StatusMode::Data, "mode.data"),
                ]
                .into_iter()
                .map(|(m, k)| (m, self.i18n.t(k).to_string()))
                .collect();
                ui.horizontal(|ui| {
                    widgets::segmented(ui, "modes", &pal, &modes, &mut self.settings.status_mode, 13.5);
                })
                .response
                .on_hover_text(self.i18n.t("mode.help"));
                ui.add_space(4.0);
            }
            ui.horizontal(|ui| {
                widgets::segmented(ui, "filters", &pal, &filters, &mut self.settings.filter, 13.5);
            });
            ui.add_space(4.0);
        }
        let items = self.filtered();
        ui.horizontal(|ui| {
            ui.label(RichText::new(self.i18n.f("list.count", &[("n", items.len().to_string())])).color(self.pal.dim).small());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (s, key) in [(ListSort::Rank, "list.sort_mw"), (ListSort::Prefix, "list.sort_az")] {
                    let on = self.settings.sort == s;
                    let text = RichText::new(self.i18n.t(key)).small().color(if on { self.pal.text } else { self.pal.dim });
                    if ui.add(egui::Button::new(text).frame(on).small()).clicked() {
                        self.settings.sort = s;
                    }
                }
            });
        });
        ui.separator();
        let row_h = 27.0;
        let mut clicked = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_h, items.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for &i in &items[range] {
                let e = &self.entities[i];
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::click());
                let p = ui.painter();
                if self.selected == Some(i) {
                    p.rect_filled(rect, 3.0, self.pal.panel_alt);
                    p.rect_stroke(rect, 3.0, Stroke::new(1.0, self.pal.accent), egui::StrokeKind::Inside);
                } else if resp.hovered() {
                    p.rect_filled(rect, 3.0, self.pal.panel_alt);
                }
                let dot = match self.status(i) {
                    Some(s) => self.status_color(s),
                    None => self.layer_hue(i).unwrap_or(self.pal.dim),
                };
                let y = rect.center().y;
                p.circle_filled(egui::pos2(rect.left() + 10.0, y), 4.0, dot);
                p.text(egui::pos2(rect.left() + 22.0, y), Align2::LEFT_CENTER, &e.prefix, FontId::monospace(14.0), self.pal.text);
                let right = match (self.settings.sort, self.rank(i)) {
                    (ListSort::Rank, Some(r)) => format!("#{r}"),
                    // QO-100 layer: the year of the latest QSO through the satellite
                    _ if self.settings.layer == Layer::Qo100 => match &self.qo100.by_entity[i] {
                        Some(q) if q.contacted => q.last.get(..4).unwrap_or("").to_string(),
                        _ => "—".to_string(),
                    },
                    _ => e.continent.clone(),
                };
                let name_x = rect.left() + 82.0;
                let right_w = p.layout_no_wrap(right.clone(), FontId::proportional(12.5), self.pal.dim).size().x;
                let max_w = rect.right() - 6.0 - right_w - 8.0 - name_x;
                let mut job = egui::text::LayoutJob::single_section(
                    self.names[i].clone(),
                    egui::TextFormat::simple(FontId::proportional(15.0), self.pal.text),
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(20.0));
                let galley = p.layout_job(job);
                let row = galley.rows.first().map(|r| r.size.y).unwrap_or(14.0);
                p.galley(egui::pos2(name_x, y - row / 2.0), galley, self.pal.text);
                p.text(egui::pos2(rect.right() - 6.0, y), Align2::RIGHT_CENTER, right, FontId::proportional(12.5), self.pal.dim);
                if resp.clicked() {
                    clicked = Some(i);
                }
            }
        });
        if let Some(i) = clicked {
            self.select(i, true);
        }
    }

    fn flag_texture(&mut self, ctx: &egui::Context, i: usize) -> Option<egui::TextureHandle> {
        if let Some(t) = self.flag_tex.get(&i) {
            return t.clone();
        }
        let tex = self.flags[i].as_ref().and_then(|f| data::decode_png(f.png)).map(|(w, h, rgba)| {
            let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
            ctx.load_texture(format!("flag-{}", self.entities[i].adif), img, egui::TextureOptions::LINEAR)
        });
        self.flag_tex.insert(i, tex.clone());
        tex
    }

    fn card(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.selected else {
            ui.add_space(20.0);
            ui.label(RichText::new(self.i18n.t("card.none")).color(self.pal.dim));
            return;
        };
        let e = self.entities[i].clone();
        let flag = self.flag_texture(ui.ctx(), i);
        let t = |k: &str| self.i18n.t(k).to_string();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(4.0);
            if let Some(tex) = &flag {
                let [w, h] = tex.size();
                let fh = 40.0;
                let fw = (fh * w as f32 / h.max(1) as f32).min(96.0);
                let resp = egui::Frame::new()
                    .stroke(Stroke::new(1.0, self.pal.dim.gamma_multiply(0.5)))
                    .show(ui, |ui| ui.add(egui::Image::new((tex.id(), Vec2::new(fw, fh)))))
                    .response;
                if let Some(f) = &self.flags[i] {
                    resp.on_hover_text(format!("{} · Wikimedia Commons · {}", t("card.flag"), f.license));
                }
                ui.add_space(4.0);
            }
            ui.label(RichText::new(&self.names[i]).size(24.0).strong());
            if self.names[i] != e.name {
                ui.label(RichText::new(&e.name).color(self.pal.dim));
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(&e.prefix).monospace().strong().size(16.0));
                ui.label(RichText::new(format!("· {} · {}{}", e.continent, t("card.adif"), e.adif)).color(self.pal.dim));
            });
            ui.add_space(4.0);
            let (stext, scol) = match self.log_status(i) {
                Some(s) => (t(Self::status_key(s)), self.status_color(s)),
                None => (t("status.no_log"), self.pal.dim),
            };
            egui::Frame::new()
                .fill(scol.gamma_multiply(0.15))
                .stroke(Stroke::new(1.0, scol))
                .corner_radius(9.0)
                .inner_margin(egui::Margin::symmetric(8, 2))
                .show(ui, |ui| ui.label(RichText::new(stext).color(scol).strong().small()));

            ui.add_space(10.0);
            egui::Frame::new()
                .fill(mix(self.pal.panel, self.pal.worked, 0.10))
                .stroke(Stroke::new(1.0, mix(self.pal.panel, self.pal.worked, 0.45)))
                .corner_radius(6.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.most_wanted_box(ui, i);
                });

            ui.add_space(10.0);
            egui::Frame::new()
                .fill(mix(self.pal.panel, self.pal.accent, 0.08))
                .stroke(Stroke::new(1.0, mix(self.pal.panel, self.pal.accent, 0.40)))
                .corner_radius(6.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.qo100_box(ui, i);
                });

            ui.add_space(10.0);
            let dim = self.pal.dim;
            let row = |ui: &mut egui::Ui, k: String, v: String| {
                ui.label(RichText::new(k).color(dim));
                ui.label(v);
                ui.end_row();
            };
            egui::Grid::new("facts").num_columns(2).spacing([12.0, 5.0]).striped(false).show(ui, |ui| {
                row(ui, t("card.cq_itu"), format!("{} / {}", e.cq, e.itu));
                row(ui, t("card.position"), fmt_pos(e.lat, e.lon));
                row(ui, t("card.utc"), format!("{:+}", e.utc_offset));
                if let Some(home) = self.home() {
                    let (d, b) = data::distance_bearing(home, (e.lat, e.lon));
                    let loc = self.settings.locator.trim().to_ascii_uppercase();
                    row(ui, self.i18n.f("card.distance", &[("loc", loc)]), format!("{:.0} km · {:.0}°", d, b));
                }
            });

            if let Some(s) = self.log.as_ref().and_then(|l| l.stats.get(&i)).cloned() {
                ui.add_space(10.0);
                ui.label(RichText::new(t("card.my_log")).strong());
                egui::Grid::new("mylog").num_columns(2).spacing([12.0, 5.0]).show(ui, |ui| {
                    row(ui, t("card.qsos"), s.qsos.to_string());
                    row(ui, t("card.bands"), sorted_bands(&s.bands).join(" "));
                    row(ui, t("card.modes"), s.modes.iter().cloned().collect::<Vec<_>>().join(" "));
                    row(ui, t("card.first_last"), format!("{} / {}", fmt_date(&s.first), fmt_date(&s.last)));
                });
                if let Some(log) = &self.log {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (c, k) in [(ModeClass::Cw, "mode.cw"), (ModeClass::Phone, "mode.phone"), (ModeClass::Data, "mode.data")] {
                            let st = match log.by_mode[c.index()].get(&i) {
                                Some(m) if m.confirmed => Status::Confirmed,
                                Some(_) => Status::Worked,
                                None => Status::Needed,
                            };
                            let col = self.status_color(st);
                            egui::Frame::new()
                                .fill(col.gamma_multiply(0.15))
                                .stroke(Stroke::new(1.0, col))
                                .corner_radius(9.0)
                                .inner_margin(egui::Margin::symmetric(7, 1))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(format!("{} · {}", t(k), t(Self::status_key(st)))).color(col).small());
                                });
                        }
                    });
                }
            }

            ui.add_space(10.0);
            ui.label(RichText::new(t("card.summary")).strong());
            self.summary(ui, i);

            ui.add_space(10.0);
            ui.label(RichText::new(t("card.prefixes")).strong());
            let shown: Vec<&str> = e
                .prefixes
                .iter()
                .map(|p| p.trim_start_matches('=').split(['(', '[', '<', '{', '~']).next().unwrap_or(p))
                .take(40)
                .collect();
            ui.label(RichText::new(shown.join(" ")).monospace().small().color(self.pal.dim));
        });
    }

    /// A normal window (not a pop-up menu), so clicking into its fields keeps it open.
    fn settings_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut about = false;
        let mut update = false;
        egui::Window::new(self.i18n.t("toolbar.settings").to_string())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(320.0)
            .anchor(Align2::RIGHT_TOP, Vec2::new(-12.0, 48.0))
            .show(ctx, |ui| {
                ui.label(self.i18n.t("toolbar.locator"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.settings.locator)
                        .hint_text(self.i18n.t("toolbar.locator_hint").to_string())
                        .desired_width(120.0),
                );
                ui.separator();
                ui.label(self.i18n.t("clublog.callsign"));
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.settings.callsign)
                        .hint_text(self.i18n.t("clublog.callsign_hint").to_string())
                        .desired_width(120.0),
                );
                if r.changed() {
                    self.settings.callsign = self.settings.callsign.trim().to_ascii_uppercase();
                    self.settings.clublog_refused = false;
                }
                ui.label(RichText::new(self.i18n.t("clublog.callsign_help")).small().color(self.pal.dim));
                ui.add_space(4.0);
                ui.label(self.i18n.t("clublog.token"));
                let r = ui.add(egui::TextEdit::singleline(&mut self.token).password(true).desired_width(300.0));
                if r.changed() {
                    self.settings.clublog_refused = false;
                    if let Err(e) = secrets::save(self.token.trim()) {
                        self.clublog_msg = self.i18n.f("clublog.token_store_error", &[("err", e)]);
                    }
                }
                ui.label(RichText::new(self.i18n.t("clublog.token_help")).small().color(self.pal.dim));
                ui.hyperlink_to(RichText::new(self.i18n.t("clublog.get_token")).small(), "https://clublog.org/edituser.php?tab=api");
                ui.add_space(4.0);
                let busy = self.clublog_rx.is_some();
                let allowed = self.can_fetch();
                if ui.add_enabled(!busy && allowed.is_ok(), egui::Button::new(self.i18n.t("clublog.update"))).clicked() {
                    update = true;
                }
                if let Err(why) = &allowed {
                    ui.label(RichText::new(why).small().color(self.pal.worked));
                }
                if !self.clublog_msg.is_empty() {
                    ui.label(RichText::new(&self.clublog_msg).small().color(self.pal.dim));
                }
                ui.separator();
                if ui.button(self.i18n.t("toolbar.about")).clicked() {
                    about = true;
                }
            });
        self.show_settings = open;
        if about {
            self.show_about = true;
        }
        if update {
            self.start_clublog_fetch(ctx);
        }
    }

    fn most_wanted_box(&self, ui: &mut egui::Ui, i: usize) {
        let t = |k: &str| self.i18n.t(k).to_string();
        let hot = self.pal.worked;
        ui.label(RichText::new(t("card.most_wanted")).color(self.pal.dim).small());
        match self.rank(i) {
            Some(r) => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("#{r}")).size(28.0).color(hot).strong());
                    ui.label(RichText::new("/ 340").color(self.pal.dim));
                });
            }
            None => {
                let k = if self.clublog_rx.is_some() { "card.loading" } else { "card.not_loaded" };
                ui.label(RichText::new(t(k)).color(self.pal.dim));
            }
        }
        let Some(cl) = &self.clublog else { return };
        let adif = self.entities[i].adif;
        if cl.activity.is_empty() {
            ui.label(RichText::new(format!("{}: {}", t("card.last_activity"), t("card.need_token"))).small().color(self.pal.dim));
        } else {
            let line = match cl.last_active_year(adif) {
                Some(y) => {
                    let ago = clublog::current_year().saturating_sub(y);
                    let ago = if ago == 0 {
                        t("card.this_year")
                    } else {
                        self.i18n.f("card.years_ago", &[("n", ago.to_string())])
                    };
                    format!("{}: {}  ({})", t("card.last_activity"), y, ago)
                }
                None => format!("{}: —", t("card.last_activity")),
            };
            ui.label(RichText::new(line).small().strong());
            ui.label(
                RichText::new(self.i18n.f("card.last_activity_hint", &[("n", clublog::ACTIVE_YEAR_MIN_QSOS.to_string())]))
                    .small()
                    .color(self.pal.dim),
            );
            if let Some(years) = cl.activity.get(&adif) {
                self.activity_chart(ui, years);
            }
        }
        ui.label(RichText::new(format!("{} · {}", t("card.mw_source"), cl.fetched_date())).small().color(self.pal.dim));
    }

    fn qo100_box(&self, ui: &mut egui::Ui, i: usize) {
        let t = |k: &str| self.i18n.t(k).to_string();
        ui.label(RichText::new(t("layer.qo100")).color(self.pal.dim).small());
        match &self.qo100.by_entity[i] {
            None => {
                ui.label(RichText::new(t("qo100.not_listed")).color(self.pal.dim));
            }
            Some(q) => {
                if q.contacted {
                    ui.label(RichText::new(t("qo100.contacted")).color(self.pal.accent).strong());
                    ui.label(
                        RichText::new(self.i18n.f("qo100.first_last", &[("first", q.first.clone()), ("last", q.last.clone())]))
                            .small(),
                    );
                } else {
                    ui.label(RichText::new(t("qo100.not_contacted")).color(self.pal.needed).strong());
                }
                if let Some(log) = &self.log {
                    let line = match log.qo100.get(&i) {
                        Some(s) => self.i18n.f(
                            "qo100.mine",
                            &[
                                ("n", s.qsos.to_string()),
                                ("status", t(Self::status_key(if s.confirmed { Status::Confirmed } else { Status::Worked }))),
                                ("last", fmt_date(&s.last)),
                            ],
                        ),
                        None => t("qo100.mine_none"),
                    };
                    ui.label(RichText::new(line).small().strong());
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new(format!("{} ", t("card.source"))).small().color(self.pal.dim));
            ui.hyperlink_to(RichText::new("QO-100 Dx Club").small(), &self.qo100.source);
            ui.label(RichText::new(format!("· {}", self.qo100.fetched)).small().color(self.pal.dim));
        });
    }

    /// Bars of QSOs per year (log scale) for the last 30 years.
    fn activity_chart(&self, ui: &mut egui::Ui, years: &std::collections::BTreeMap<u16, u32>) {
        let last = clublog::current_year();
        let first = last - 29;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
        let p = ui.painter();
        p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, self.pal.border));
        let max = years.values().copied().max().unwrap_or(1).max(1) as f32;
        let w = rect.width() / 30.0;
        let mut hover_text = None;
        for (k, y) in (first..=last).enumerate() {
            let n = years.get(&y).copied().unwrap_or(0);
            let x0 = rect.left() + k as f32 * w;
            let bar = egui::Rect::from_min_max(egui::pos2(x0 + 1.0, rect.top()), egui::pos2(x0 + w - 1.0, rect.bottom()));
            if n > 0 {
                let h = ((n as f32).ln_1p() / max.ln_1p()) * (rect.height() - 12.0) + 2.0;
                let col = if n >= clublog::ACTIVE_YEAR_MIN_QSOS { self.pal.worked } else { self.pal.dim };
                p.rect_filled(egui::Rect::from_min_max(egui::pos2(bar.left(), rect.bottom() - h), bar.right_bottom()), 1.0, col);
            }
            if resp.hover_pos().is_some_and(|hp| bar.contains(hp)) {
                hover_text = Some(format!("{y}: {n} QSO"));
            }
        }
        let font = FontId::proportional(11.0);
        p.text(rect.left_top(), Align2::LEFT_TOP, first.to_string(), font.clone(), self.pal.dim);
        p.text(rect.right_top(), Align2::RIGHT_TOP, last.to_string(), font, self.pal.dim);
        if let Some(t) = hover_text {
            resp.on_hover_text(t);
        }
        ui.add_space(2.0);
    }

    fn summary(&self, ui: &mut egui::Ui, i: usize) {
        let w = &self.wiki[i];
        let lang = self.i18n.code();
        let (art, fallback) = match (w.articles.get(lang), w.articles.get("en")) {
            (Some(a), _) => (a, false),
            (None, Some(a)) => (a, true),
            (None, None) => {
                ui.label(RichText::new(self.i18n.t("card.no_summary")).color(self.pal.dim).italics());
                return;
            }
        };
        if fallback {
            ui.label(RichText::new(self.i18n.t("card.in_english")).color(self.pal.dim).small().italics());
        } else if art.translated {
            ui.label(RichText::new(self.i18n.t("card.translated")).color(self.pal.dim).small().italics());
        }
        // a looser line height reads better in longer paragraphs
        let size = 15.0;
        let mut job = egui::text::LayoutJob::default();
        job.append(
            &art.text,
            0.0,
            egui::TextFormat {
                font_id: FontId::proportional(size),
                color: self.pal.text,
                line_height: Some((size * 1.55).round()),
                ..Default::default()
            },
        );
        ui.add(egui::Label::new(job).wrap());
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.label(RichText::new(self.i18n.t("card.source")).small().color(self.pal.dim));
            let link = if art.translated { format!("Wikipedia (EN): {}", art.title) } else { format!("Wikipedia: {}", art.title) };
            ui.hyperlink_to(RichText::new(link).small(), &art.url);
            ui.label(RichText::new("· CC BY-SA 4.0").small().color(self.pal.dim));
        });
        if let Some(f) = &self.flags[i] {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.label(RichText::new(format!("{}:", self.i18n.t("card.flag"))).small().color(self.pal.dim));
                ui.hyperlink_to(RichText::new("Wikimedia Commons").small(), &f.page);
                ui.label(RichText::new(format!("· {}", f.license)).small().color(self.pal.dim));
            });
        }
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let dim = self.pal.dim;
            if let Some(log) = &self.log {
                let qo = self.settings.layer == Layer::Qo100;
                let stats = if qo {
                    &log.qo100
                } else if self.settings.layer == Layer::Status {
                    self.mode_stats(log)
                } else {
                    &log.stats
                };
                let worked = stats.len();
                let confirmed = stats.values().filter(|s| s.confirmed).count();
                let mode_key = match self.settings.status_mode {
                    StatusMode::All => None,
                    StatusMode::Cw => Some("mode.cw"),
                    StatusMode::Phone => Some("mode.phone"),
                    StatusMode::Data => Some("mode.data"),
                };
                if let (false, Layer::Status, Some(k)) = (qo, self.settings.layer, mode_key) {
                    ui.label(RichText::new(format!("[{}]", self.i18n.t(k))).color(self.pal.accent).strong());
                }
                ui.label(
                    RichText::new(self.i18n.f(
                        if qo { "bar.qo100" } else { "bar.dxcc" },
                        &[
                            ("worked", worked.to_string()),
                            ("confirmed", confirmed.to_string()),
                            ("total", self.qo100.count.to_string()),
                        ],
                    ))
                    .color(self.pal.text),
                );
                ui.label(RichText::new(self.i18n.f("bar.qsos", &[("n", log.qsos.len().to_string())])).color(dim));
                if log.unknown > 0 {
                    ui.label(RichText::new(self.i18n.f("bar.unknown", &[("n", log.unknown.to_string())])).color(dim));
                }
            } else {
                ui.label(RichText::new(self.i18n.t("status.no_log")).color(dim));
            }
            if let Some(cl) = &self.clublog {
                ui.label(RichText::new(format!("Most Wanted: Club Log {}", cl.fetched_date())).color(dim));
            }
            if !self.message.is_empty() {
                ui.label(RichText::new(&self.message).color(dim));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let z = self.map.zoom / (MapView::min_zoom(ui.ctx().content_rect()).max(0.1));
                ui.label(RichText::new(self.i18n.f("bar.zoom", &[("z", format!("{:.1}", z.max(1.0)))])).color(dim));
            });
        });
    }
}

fn fmt_pos(lat: f32, lon: f32) -> String {
    format!(
        "{:.2}° {}, {:.2}° {}",
        lat.abs(),
        if lat >= 0.0 { 'N' } else { 'S' },
        lon.abs(),
        if lon >= 0.0 { 'E' } else { 'W' }
    )
}

/// Bands from low to high frequency, unknown names last.
fn sorted_bands(b: &std::collections::BTreeSet<String>) -> Vec<String> {
    const ORDER: [&str; 26] = [
        "2190m", "630m", "560m", "160m", "80m", "60m", "40m", "30m", "20m", "17m", "15m", "12m", "10m", "8m",
        "6m", "5m", "4m", "2m", "1.25m", "70cm", "33cm", "23cm", "13cm", "9cm", "6cm", "3cm",
    ];
    let mut v: Vec<String> = b.iter().cloned().collect();
    v.sort_by_key(|x| ORDER.iter().position(|o| o == x).unwrap_or(usize::MAX));
    v
}

fn fmt_date(d: &str) -> String {
    if d.len() == 8 { format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..]) } else { d.to_string() }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_clublog();
        let pal = self.pal;
        let bar = |m: i8| egui::Frame::new().fill(pal.panel).inner_margin(egui::Margin::symmetric(10, m)).stroke(Stroke::new(1.0, pal.border));

        egui::Panel::top("toolbar").frame(bar(7)).show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").frame(bar(3)).show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("list")
            .frame(egui::Frame::new().fill(pal.panel).inner_margin(8.0).stroke(Stroke::new(1.0, pal.border)))
            .default_size(270.0)
            .min_size(200.0)
            .show(ui, |ui| self.list(ui));
        egui::Panel::right("card")
            .frame(egui::Frame::new().fill(pal.panel).inner_margin(12.0).stroke(Stroke::new(1.0, pal.border)))
            .default_size(320.0)
            .min_size(260.0)
            .show(ui, |ui| self.card(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(pal.sea)).show(ui, |ui| {
            let (fill, marker) = self.colors();
            let out = self.map.show(
                ui,
                &MapInput {
                    entities: &self.entities,
                    names: &self.names,
                    world: &self.world,
                    fill: &fill,
                    marker: &marker,
                    extent: &self.extent,
                    selected: self.selected,
                    home: self.home(),
                    sea: pal.sea,
                    land: pal.land,
                    coast: pal.coast,
                    grid: pal.grid,
                    label: pal.text,
                    highlight: pal.highlight,
                },
            );
            if let Some(i) = out.clicked {
                self.select(i, false);
            }
            self.legend(ui);
        });

        if self.show_settings {
            self.settings_window(ui.ctx());
        }
        if self.show_about {
            let mut open = true;
            egui::Window::new(self.i18n.t("about.title"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ui.ctx(), |ui| {
                    ui.label(RichText::new(format!("DXCC Explorer {}", env!("CARGO_PKG_VERSION"))).strong());
                    ui.label(self.i18n.t("about.text"));
                    ui.add_space(6.0);
                    ui.label(RichText::new(self.i18n.t("about.data")).small());
                });
            self.show_about = open;
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.settings);
    }
}

impl App {
    fn legend(&self, ui: &mut egui::Ui) {
        let status_items = || {
            vec![
                (self.status_color(Status::Confirmed), "status.confirmed"),
                (self.status_color(Status::Worked), "status.worked"),
                (self.status_color(Status::Needed), "status.needed"),
            ]
        };
        let items: Vec<(Color32, &str)> = match (self.settings.layer, self.log.is_some()) {
            (Layer::Status, true) => status_items(),
            (Layer::Qo100, true) => {
                let mut v = status_items();
                v.push((self.pal.land, "qo100.legend_outside"));
                v
            }
            (Layer::Qo100, false) => vec![
                (self.pal.accent, "qo100.legend_contacted"),
                (self.pal.needed, "qo100.legend_not_contacted"),
                (self.pal.land, "qo100.legend_outside"),
            ],
            _ => return,
        };
        let rect = ui.max_rect();
        let p = ui.painter();
        let font = FontId::proportional(14.0);
        let mut x = rect.left() + 22.0;
        let y = rect.bottom() - 22.0;
        let widths: Vec<f32> = items
            .iter()
            .map(|(_, k)| p.layout_no_wrap(self.i18n.t(k).to_string(), font.clone(), self.pal.text).size().x + 30.0)
            .collect();
        let bg = egui::Rect::from_min_size(egui::pos2(rect.left() + 10.0, y - 16.0), Vec2::new(widths.iter().sum::<f32>() + 8.0, 32.0));
        p.rect_filled(bg, 6.0, self.pal.panel.gamma_multiply(0.92));
        p.rect_stroke(bg, 6.0, Stroke::new(1.0, self.pal.border), egui::StrokeKind::Inside);
        for ((c, k), w) in items.iter().zip(widths) {
            p.circle_filled(egui::pos2(x, y), 5.0, *c);
            p.circle_stroke(egui::pos2(x, y), 5.0, Stroke::new(1.0, self.pal.dim.gamma_multiply(0.6)));
            p.text(egui::pos2(x + 10.0, y), Align2::LEFT_CENTER, self.i18n.t(k), font.clone(), self.pal.text);
            x += w;
        }
    }
}
