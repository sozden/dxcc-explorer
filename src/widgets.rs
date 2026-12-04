//! Small custom widgets.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2, epaint};

use crate::theme::{Palette, mix};

/// Segmented control: a recessed track with a raised, gradient "pill" that slides
/// under the selected item. Returns true when the selection changed.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id: &str,
    pal: &Palette,
    items: &[(T, String)],
    current: &mut T,
    font: f32,
) -> bool {
    let font_id = FontId::proportional(font);
    let pad = (font * 0.95).round();
    let h = (font * 2.0).round();
    let inset = 3.0;
    let widths: Vec<f32> = items
        .iter()
        .map(|(_, s)| ui.painter().layout_no_wrap(s.clone(), font_id.clone(), pal.text).size().x + 2.0 * pad)
        .collect();
    let total = widths.iter().sum::<f32>() + 2.0 * inset;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
    let p = ui.painter_at(rect.expand(6.0));
    let r = h / 2.0;

    // recessed track: darker fill, shadow along the top inner edge, light rim at the bottom
    let track = mix(pal.panel, if pal.dark { Color32::BLACK } else { pal.text }, if pal.dark { 0.35 } else { 0.08 });
    p.rect_filled(rect, r, track);
    let top_shade = Color32::from_black_alpha(if pal.dark { 90 } else { 40 });
    gradient_rrect(&p, Rect::from_min_size(rect.min, Vec2::new(rect.width(), h * 0.45)), r, top_shade, Color32::TRANSPARENT);
    p.rect_stroke(rect, r, Stroke::new(1.0, mix(pal.border, Color32::BLACK, 0.2)), egui::StrokeKind::Inside);
    p.line_segment(
        [Pos2::new(rect.left() + r, rect.bottom() - 0.5), Pos2::new(rect.right() - r, rect.bottom() - 0.5)],
        Stroke::new(1.0, Color32::from_white_alpha(if pal.dark { 18 } else { 140 })),
    );

    // segment rects
    let mut x = rect.left() + inset;
    let segs: Vec<Rect> = widths
        .iter()
        .map(|w| {
            let s = Rect::from_min_size(Pos2::new(x, rect.top() + inset), Vec2::new(*w, h - 2.0 * inset));
            x += w;
            s
        })
        .collect();
    let sel = items.iter().position(|(v, _)| v == current).unwrap_or(0);

    // sliding pill
    let ctx = ui.ctx().clone();
    let ax = ctx.animate_value_with_time(egui::Id::new((id, "x")), segs[sel].left(), 0.16);
    let aw = ctx.animate_value_with_time(egui::Id::new((id, "w")), segs[sel].width(), 0.16);
    let pill = Rect::from_min_size(Pos2::new(ax, segs[sel].top()), Vec2::new(aw, segs[sel].height()));
    let pr = pill.height() / 2.0;
    let shadow = epaint::Shadow { offset: [0, 2], blur: 6, spread: 0, color: Color32::from_black_alpha(if pal.dark { 140 } else { 70 }) };
    p.add(shadow.as_shape(pill, CornerRadius::same(pr as u8)));
    let top = mix(pal.accent, Color32::WHITE, 0.28);
    let bottom = mix(pal.accent, Color32::BLACK, 0.18);
    gradient_rrect(&p, pill, pr, top, bottom);
    // glossy highlight on the upper half and a crisp rim
    gradient_rrect(
        &p,
        Rect::from_min_size(pill.min + Vec2::new(2.0, 1.0), Vec2::new(pill.width() - 4.0, pill.height() * 0.48)),
        pr - 1.0,
        Color32::from_white_alpha(70),
        Color32::from_white_alpha(8),
    );
    p.rect_stroke(pill, pr, Stroke::new(1.0, mix(pal.accent, Color32::BLACK, 0.35)), egui::StrokeKind::Inside);

    let mut changed = false;
    for (i, ((v, label), seg)) in items.iter().zip(&segs).enumerate() {
        let resp = ui.interact(*seg, egui::Id::new((id, i)), Sense::click());
        let on = i == sel;
        if resp.hovered() && !on {
            p.rect_filled(seg.shrink(1.0), seg.height() / 2.0, Color32::from_white_alpha(if pal.dark { 12 } else { 60 }));
        }
        if resp.clicked() && !on {
            *current = *v;
            changed = true;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // thin dividers between unselected neighbours
        if i > 0 && i != sel && i - 1 != sel {
            let dx = seg.left();
            p.line_segment(
                [Pos2::new(dx, seg.top() + 6.0), Pos2::new(dx, seg.bottom() - 6.0)],
                Stroke::new(1.0, pal.border),
            );
        }
        let c = seg.center();
        if on {
            p.text(c + Vec2::new(0.0, 1.0), Align2::CENTER_CENTER, label, font_id.clone(), Color32::from_black_alpha(70));
            p.text(c, Align2::CENTER_CENTER, label, font_id.clone(), pal.on_accent);
        } else {
            p.text(c, Align2::CENTER_CENTER, label, font_id.clone(), if resp.hovered() { pal.text } else { mix(pal.text, pal.dim, 0.35) });
        }
    }
    changed
}

/// Rounded rectangle filled with a vertical gradient (a triangle fan, the shape is convex).
pub fn gradient_rrect(p: &egui::Painter, rect: Rect, radius: f32, top: Color32, bottom: Color32) {
    let r = radius.min(rect.height() / 2.0).min(rect.width() / 2.0).max(0.0);
    let mut pts = Vec::with_capacity(4 * 9);
    let corners = [
        (Pos2::new(rect.right() - r, rect.top() + r), -90.0f32),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0),
        (Pos2::new(rect.left() + r, rect.bottom() - r), 90.0),
        (Pos2::new(rect.left() + r, rect.top() + r), 180.0),
    ];
    for (c, a0) in corners {
        for k in 0..=8 {
            let a = (a0 + k as f32 * 90.0 / 8.0).to_radians();
            pts.push(c + Vec2::new(a.cos(), a.sin()) * r);
        }
    }
    let col = |y: f32| {
        let t = ((y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
        lerp_color(top, bottom, t)
    };
    let mut mesh = egui::Mesh::default();
    let center = rect.center();
    mesh.colored_vertex(center, col(center.y));
    for q in &pts {
        mesh.colored_vertex(*q, col(q.y));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(Shape::mesh(mesh));
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}
