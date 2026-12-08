//! Fogbreak Tidal Strata palette & Geist >= 12px typography overlay for egui.

use egui::{Color32, Context, CornerRadius, Stroke, Visuals};
use fogbreak_craft_theme::{
    CARMEL_STONE_HEX, CARMEL_STONE_RGB, FOGBREAK_TEAL_RGB, FONT_FAMILY_SANS, MONTEREY_SHALE_HEX,
    MONTEREY_SHALE_RGB, ThemePalette, clamp_font_size, palette,
};

const fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub const CARMEL_STONE: Color32 = rgb(CARMEL_STONE_RGB);
pub const MONTEREY_SHALE: Color32 = rgb(MONTEREY_SHALE_RGB);
pub const FOGBREAK_TEAL: Color32 = rgb(FOGBREAK_TEAL_RGB);

/// Resolve initial dark mode from `?theme=dark|light` or browser media query.
pub fn initial_dark_mode() -> bool {
    #[cfg(target_arch = "wasm32")]
    if let Some(win) = web_sys::window() {
        if let Ok(search) = win.location().search()
            && let Ok(params) = web_sys::UrlSearchParams::new_with_str(&search)
            && let Some(t) = params.get("theme")
        {
            if t.eq_ignore_ascii_case("light") {
                return false;
            }
            if t.eq_ignore_ascii_case("dark") {
                return true;
            }
        }
        if let Ok(Some(mql)) = win.match_media("(prefers-color-scheme: dark)") {
            return mql.matches();
        }
    }
    true
}

/// Sync the HTML document's `data-theme`, background token, and Geist font-family so CSS matches egui.
pub fn sync_document_theme(dark: bool) {
    #[cfg(target_arch = "wasm32")]
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        if let Some(el) = doc.document_element() {
            let _ = el.set_attribute("data-theme", if dark { "dark" } else { "light" });
        }
        if let Some(body) = doc.body() {
            let bg = if dark { MONTEREY_SHALE_HEX } else { CARMEL_STONE_HEX };
            let _ = body.style().set_property("background", bg);
            let _ = body.style().set_property("font-family", FONT_FAMILY_SANS);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = dark;
}

/// Apply the Fogbreak Tidal Strata palette (`#18222F` / `#E8EEF3`) and `Geist >= 12px` floor to `ctx`.
pub fn apply_palette(ctx: &Context, dark: bool) {
    let p: ThemePalette = palette(dark);
    let bg = rgb(p.background);
    let panel = rgb(p.surface);
    let border = rgb(p.border);
    let text = rgb(p.text);
    let dim = rgb(p.muted_text);
    let accent = rgb(p.accent);

    let mut visuals = if dark { Visuals::dark() } else { Visuals::light() };
    visuals.panel_fill = panel;
    visuals.window_fill = bg;
    visuals.extreme_bg_color = bg;
    visuals.faint_bg_color = if dark {
        Color32::from_rgb(0x16, 0x20, 0x2D)
    } else {
        Color32::from_rgb(0xED, 0xF2, 0xF7)
    };
    visuals.window_stroke = Stroke::new(1.0, border);
    visuals.window_corner_radius = CornerRadius::same(6);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.selection.bg_fill = accent;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.hyperlink_color = accent;
    visuals.widgets.noninteractive.bg_fill = panel;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, text);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border);
    visuals.widgets.inactive.bg_fill = bg;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, text);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, border);
    visuals.widgets.hovered.bg_fill = accent.gamma_multiply(0.18);
    visuals.widgets.hovered.weak_bg_fill = accent.gamma_multiply(0.14);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, text);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, accent);
    visuals.widgets.active.bg_fill = accent;
    visuals.widgets.active.weak_bg_fill = accent;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.open.bg_fill = panel;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, dim);
    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|style| {
        for font_id in style.text_styles.values_mut() {
            font_id.size = clamp_font_size(font_id.size);
        }
    });
}
