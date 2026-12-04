//! Colour themes. All share the same layout; only the palette changes.

use eframe::egui::{self, Color32, Stroke};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeId {
    #[default]
    Night,
    Atlas,
    Dashboard,
    Amber,
}

impl ThemeId {
    pub const ALL: [ThemeId; 4] = [ThemeId::Night, ThemeId::Atlas, ThemeId::Dashboard, ThemeId::Amber];

    /// i18n key of the theme name.
    pub fn key(self) -> &'static str {
        match self {
            ThemeId::Night => "theme.night",
            ThemeId::Atlas => "theme.atlas",
            ThemeId::Dashboard => "theme.dashboard",
            ThemeId::Amber => "theme.amber",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub panel_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub sea: Color32,
    pub land: Color32,
    pub coast: Color32,
    pub grid: Color32,
    pub confirmed: Color32,
    pub worked: Color32,
    pub needed: Color32,
    pub highlight: Color32,
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn palette(id: ThemeId) -> Palette {
    match id {
        ThemeId::Night => Palette {
            dark: true,
            bg: hex(0x0e141b),
            panel: hex(0x111922),
            panel_alt: hex(0x16212d),
            border: hex(0x1d2733),
            text: hex(0xd7e0ea),
            dim: hex(0x8fa1b4),
            accent: hex(0x1f6feb),
            on_accent: Color32::WHITE,
            sea: hex(0x0b2033),
            land: hex(0x1f2c3a),
            coast: hex(0x3a5068),
            grid: hex(0x14304a),
            confirmed: hex(0x3fb950),
            worked: hex(0xd29922),
            needed: hex(0xf85149),
            highlight: Color32::WHITE,
        },
        ThemeId::Atlas => Palette {
            dark: false,
            bg: hex(0xf6f3ec),
            panel: hex(0xece7db),
            panel_alt: hex(0xe2dccd),
            border: hex(0xd6cfbf),
            text: hex(0x2b2a27),
            dim: hex(0x8a826f),
            accent: hex(0x2f5d50),
            on_accent: Color32::WHITE,
            sea: hex(0xdfe9ee),
            land: hex(0xe9e2cf),
            coast: hex(0xa99f86),
            grid: hex(0xc9d7de),
            confirmed: hex(0x2f7d4f),
            worked: hex(0xc99a2e),
            needed: hex(0xb0402f),
            highlight: hex(0x2b2a27),
        },
        ThemeId::Dashboard => Palette {
            dark: false,
            bg: hex(0xf4f6f9),
            panel: hex(0xffffff),
            panel_alt: hex(0xeef2f6),
            border: hex(0xdde3ea),
            text: hex(0x1c2430),
            dim: hex(0x5a6676),
            accent: hex(0x0b63c5),
            on_accent: Color32::WHITE,
            sea: hex(0xe8f0f7),
            land: hex(0xd3dbe4),
            coast: hex(0xffffff),
            grid: hex(0xd5e1ec),
            confirmed: hex(0x1a7f37),
            worked: hex(0xe3a008),
            needed: hex(0xc4321c),
            highlight: hex(0x0b63c5),
        },
        ThemeId::Amber => Palette {
            dark: true,
            bg: hex(0x14161a),
            panel: hex(0x1a1d22),
            panel_alt: hex(0x262013),
            border: hex(0x2a2e36),
            text: hex(0xe6e6e6),
            dim: hex(0x8b8f99),
            accent: hex(0xe0a526),
            on_accent: hex(0x14161a),
            sea: hex(0x101317),
            land: hex(0x252930),
            coast: hex(0x353a43),
            grid: hex(0x1b1e23),
            confirmed: hex(0x5fb878),
            worked: hex(0xe0a526),
            needed: hex(0xf0715a),
            highlight: hex(0xe0a526),
        },
    }
}

/// Linear mix of two colours, `t` = 0 gives `a`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn apply(ctx: &egui::Context, p: &Palette) {
    let theme = if p.dark { egui::Theme::Dark } else { egui::Theme::Light };
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.extreme_bg_color = p.bg;
    v.faint_bg_color = p.panel_alt;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0, p.on_accent);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.bg_fill = p.panel;
    for (wv, t) in [(&mut w.inactive, 0.0), (&mut w.hovered, 0.08), (&mut w.active, 0.16)] {
        let base = mix(p.panel_alt, p.text, t);
        wv.bg_fill = base;
        wv.weak_bg_fill = base;
        wv.bg_stroke = Stroke::new(1.0, mix(p.border, p.text, t));
    }
    w.open.weak_bg_fill = p.panel_alt;
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, v);
}

/// Larger text than egui's defaults, and room for it.
pub fn apply_fonts(ctx: &egui::Context) {
    use egui::{FontFamily, FontId, TextStyle};
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::new(12.5, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(15.5, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(15.5, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(14.5, FontFamily::Monospace)),
            (TextStyle::Heading, FontId::new(22.0, FontFamily::Proportional)),
        ]
        .into();
        s.spacing.interact_size.y = 26.0;
        s.spacing.button_padding = egui::vec2(9.0, 4.0);
        s.spacing.item_spacing = egui::vec2(8.0, 5.0);
    });
}
