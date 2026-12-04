//! Zoomable, pannable world map (equirectangular projection), drawn with
//! the egui painter from the built-in Natural Earth polygons.

use eframe::egui::{self, Align2, Color32, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use crate::data::{Entity, MapPoly};

pub struct MapView {
    /// Map centre (lon, lat).
    pub center: [f32; 2],
    /// Pixels per degree; 0 = not yet fitted to the window.
    pub zoom: f32,
    /// Animated fly-to target (lon, lat, zoom).
    target: Option<[f32; 3]>,
}

impl Default for MapView {
    fn default() -> Self {
        Self { center: [10.0, 20.0], zoom: 0.0, target: None }
    }
}

/// What the map needs to draw one frame.
pub struct MapInput<'a> {
    pub entities: &'a [Entity],
    /// Display names, in the current language.
    pub names: &'a [String],
    pub world: &'a [MapPoly],
    /// Fill colour of each entity's land.
    pub fill: &'a [Color32],
    /// Marker colour of each entity (`None` = no marker).
    pub marker: &'a [Option<Color32>],
    /// Largest polygon extent of each entity in degrees (0 = no polygon).
    pub extent: &'a [f32],
    pub selected: Option<usize>,
    pub home: Option<(f32, f32)>,
    pub sea: Color32,
    pub land: Color32,
    pub coast: Color32,
    pub grid: Color32,
    pub label: Color32,
    pub highlight: Color32,
}

#[derive(Default)]
pub struct MapOutput {
    pub clicked: Option<usize>,
}

const MAX_ZOOM: f32 = 400.0;

impl MapView {
    pub fn min_zoom(rect: Rect) -> f32 {
        (rect.width() / 360.0).min(rect.height() / 170.0)
    }

    pub fn fly_to(&mut self, lon: f32, lat: f32, zoom: f32) {
        self.target = Some([lon, lat, zoom]);
    }

    pub fn reset(&mut self) {
        self.target = Some([10.0, 20.0, 0.0]);
    }

    pub fn show(&mut self, ui: &mut egui::Ui, inp: &MapInput) -> MapOutput {
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let min_zoom = Self::min_zoom(rect);
        if self.zoom <= 0.0 {
            self.zoom = (rect.width() / 360.0).max(min_zoom);
        }

        // ---- input
        if let Some([lon, lat, z]) = self.target {
            let z = if z <= 0.0 { (rect.width() / 360.0).max(min_zoom) } else { z.clamp(min_zoom, MAX_ZOOM) };
            let dt = ui.input(|i| i.stable_dt).min(0.05);
            let k = 1.0 - (-dt * 9.0).exp();
            let mut dlon = lon - self.center[0];
            if dlon > 180.0 { dlon -= 360.0 } else if dlon < -180.0 { dlon += 360.0 }
            self.center[0] += dlon * k;
            self.center[1] += (lat - self.center[1]) * k;
            self.zoom *= (z / self.zoom).powf(k);
            if dlon.abs() < 0.01 && (lat - self.center[1]).abs() < 0.01 && (self.zoom / z - 1.0).abs() < 0.003 {
                self.target = None;
            }
            ui.ctx().request_repaint();
        }
        if resp.dragged() {
            self.target = None;
            let d = resp.drag_delta();
            self.center[0] -= d.x / self.zoom;
            self.center[1] += d.y / self.zoom;
        }
        if resp.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let factor = (scroll * 0.0025).exp() * pinch;
            if (factor - 1.0).abs() > 1e-4 {
                self.target = None;
                if let Some(p) = resp.hover_pos() {
                    let before = self.to_lonlat(rect, p);
                    self.zoom = (self.zoom * factor).clamp(min_zoom, MAX_ZOOM);
                    let after = self.to_lonlat(rect, p);
                    self.center[0] += before.0 - after.0;
                    self.center[1] += before.1 - after.1;
                }
            }
        }
        if resp.double_clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                let (lon, lat) = self.to_lonlat(rect, p);
                self.fly_to(lon, lat, self.zoom * 2.0);
            }
        }
        self.center[0] = (self.center[0] + 540.0).rem_euclid(360.0) - 180.0;
        let half_h = rect.height() / 2.0 / self.zoom;
        self.center[1] = if half_h >= 90.0 { 0.0 } else { self.center[1].clamp(-90.0 + half_h, 90.0 - half_h) };

        // ---- paint
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, inp.sea);
        let z = self.zoom;
        let c = rect.center();
        let view_w = rect.width() / z;
        // world copies needed so the map wraps around the date line
        let offsets: Vec<f32> = [-360.0f32, 0.0, 360.0]
            .into_iter()
            .filter(|o| {
                let l = self.center[0] - view_w / 2.0 - o;
                let r = self.center[0] + view_w / 2.0 - o;
                r > -180.0 && l < 180.0
            })
            .collect();
        let to_screen = |lon: f32, lat: f32, off: f32| {
            Pos2::new(c.x + (lon + off - self.center[0]) * z, c.y - (lat - self.center[1]) * z)
        };
        let visible = |p: &MapPoly, off: f32| {
            let a = to_screen(p.min[0], p.max[1], off);
            let b = to_screen(p.max[0], p.min[1], off);
            Rect::from_min_max(a, b).intersects(rect)
        };

        // graticule
        let step = if z > 40.0 { 5.0 } else if z > 12.0 { 10.0 } else { 30.0 };
        let gs = Stroke::new(1.0, inp.grid);
        for &off in &offsets {
            let mut lon = -180.0;
            while lon <= 180.0 {
                let x = to_screen(lon, 0.0, off).x;
                painter.line_segment([Pos2::new(x, to_screen(0.0, 90.0, off).y), Pos2::new(x, to_screen(0.0, -90.0, off).y)], gs);
                lon += step;
            }
        }
        let mut lat = -90.0 + step;
        while lat < 90.0 {
            let y = to_screen(0.0, lat, 0.0).y;
            painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], gs);
            lat += step;
        }

        // land
        let mut mesh = Mesh::default();
        for p in inp.world {
            let col = p.entity.map_or(inp.land, |e| inp.fill[e]);
            for &off in &offsets {
                if !visible(p, off) {
                    continue;
                }
                let base = mesh.vertices.len() as u32;
                for v in &p.verts {
                    mesh.colored_vertex(to_screen(v[0], v[1], off), col);
                }
                mesh.indices.extend(p.tris.iter().map(|i| base + i));
            }
        }
        painter.add(Shape::mesh(mesh));

        // coast and borders
        let cw = (0.4 + z * 0.02).min(1.2);
        let cs = Stroke::new(cw, inp.coast);
        for p in inp.world {
            for &off in &offsets {
                if !visible(p, off) {
                    continue;
                }
                for r in &p.rings {
                    let pts: Vec<Pos2> = p.verts[r.clone()].iter().map(|v| to_screen(v[0], v[1], off)).collect();
                    painter.add(Shape::closed_line(pts, cs));
                }
            }
        }

        // selected entity outline
        if let Some(sel) = inp.selected {
            let hs = Stroke::new(2.0, inp.highlight);
            for p in inp.world.iter().filter(|p| p.entity == Some(sel)) {
                for &off in &offsets {
                    if visible(p, off) {
                        let r = &p.rings[0];
                        let pts: Vec<Pos2> = p.verts[r.clone()].iter().map(|v| to_screen(v[0], v[1], off)).collect();
                        painter.add(Shape::closed_line(pts, hs));
                    }
                }
            }
        }

        // markers for entities that are too small to see as land
        let pointer = resp.hover_pos();
        let mut hovered: Option<(usize, f32)> = None;
        let dot_r = 3.6;
        for (i, e) in inp.entities.iter().enumerate() {
            let Some(col) = inp.marker[i] else { continue };
            if inp.extent[i] * z > 14.0 && inp.selected != Some(i) {
                continue;
            }
            for &off in &offsets {
                let pos = to_screen(e.lon, e.lat, off);
                if !rect.expand(6.0).contains(pos) {
                    continue;
                }
                painter.circle(pos, dot_r, col, Stroke::new(1.0, inp.sea));
                if let Some(pp) = pointer {
                    let d = pp.distance(pos);
                    if d < 8.0 && hovered.is_none_or(|(_, hd)| d < hd) {
                        hovered = Some((i, d));
                    }
                }
            }
        }

        // labels when zoomed in
        if z > 9.0 {
            let font = FontId::proportional(if z > 30.0 { 13.5 } else { 12.0 });
            for e in inp.entities {
                for &off in &offsets {
                    let pos = to_screen(e.lon, e.lat, off);
                    if rect.contains(pos) {
                        painter.text(pos + Vec2::new(5.0, -4.0), Align2::LEFT_BOTTOM, &e.prefix, font.clone(), inp.label);
                    }
                }
            }
        }

        // home QTH
        if let Some((lat, lon)) = inp.home {
            for &off in &offsets {
                let p = to_screen(lon, lat, off);
                let s = Stroke::new(1.6, inp.highlight);
                painter.line_segment([p - Vec2::new(6.0, 0.0), p + Vec2::new(6.0, 0.0)], s);
                painter.line_segment([p - Vec2::new(0.0, 6.0), p + Vec2::new(0.0, 6.0)], s);
                painter.circle_stroke(p, 3.5, s);
            }
        }

        // selected marker ring
        if let Some(sel) = inp.selected {
            let e = &inp.entities[sel];
            for &off in &offsets {
                let p = to_screen(e.lon, e.lat, off);
                painter.circle_stroke(p, 7.5, Stroke::new(1.6, inp.highlight));
            }
        }

        // hover: markers first, then land (topmost polygon wins)
        let mut hovered = hovered.map(|h| h.0);
        if hovered.is_none() {
            if let Some(pp) = pointer {
                let (lon, lat) = self.to_lonlat(rect, pp);
                let lon = (lon + 540.0).rem_euclid(360.0) - 180.0;
                hovered = inp.world.iter().rev().find(|p| p.entity.is_some() && p.contains(lon, lat)).and_then(|p| p.entity);
            }
        }
        if let (Some(h), Some(pp)) = (hovered, pointer) {
            let e = &inp.entities[h];
            let text = format!("{}  {}", e.prefix, inp.names[h]);
            let galley = painter.layout_no_wrap(text, FontId::proportional(14.5), inp.label);
            let r = Rect::from_min_size(pp + Vec2::new(14.0, 10.0), galley.size() + Vec2::new(12.0, 6.0));
            painter.rect_filled(r, 4.0, inp.sea.gamma_multiply(0.92));
            painter.rect_stroke(r, 4.0, Stroke::new(1.0, inp.coast), egui::StrokeKind::Inside);
            painter.galley(r.min + Vec2::new(6.0, 3.0), galley, inp.label);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        MapOutput { clicked: if resp.clicked() { hovered } else { None } }
    }

    fn to_lonlat(&self, rect: Rect, p: Pos2) -> (f32, f32) {
        let c = rect.center();
        (self.center[0] + (p.x - c.x) / self.zoom, self.center[1] - (p.y - c.y) / self.zoom)
    }
}
