//! TerrapinGit's look: the TortoiseGit layouts with a clean, light theme
//! (soft greys, gentle rounding, one blue accent) and a few helper widgets:
//! sections, links, buttons, status icons, ref labels and table headers.

use crate::git::{FileStatus, RefKind, RefLabel};
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Rect, Rounding, Stroke, TextStyle, Vec2};

pub const DIALOG_BG: Color32 = Color32::from_rgb(246, 247, 249);
pub const LIST_BG: Color32 = Color32::WHITE;
pub const CARD_BG: Color32 = Color32::WHITE;
pub const BORDER: Color32 = Color32::from_rgb(214, 218, 225);
pub const ETCH: Color32 = Color32::from_rgb(228, 231, 236);
pub const HEADER_BG: Color32 = Color32::from_rgb(248, 249, 251);
pub const TEXT: Color32 = Color32::from_rgb(32, 36, 42);
pub const MUTED: Color32 = Color32::from_rgb(105, 112, 122);
pub const ACCENT: Color32 = Color32::from_rgb(37, 99, 235);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(29, 78, 216);
pub const LINK: Color32 = ACCENT;
pub const SEL_BG: Color32 = Color32::from_rgb(222, 235, 255);
pub const RADIUS: f32 = 4.0;

pub fn apply(ctx: &egui::Context, font_size: f32) {
    install_fonts(ctx);
    let mut v = egui::Visuals::light();
    v.override_text_color = Some(TEXT);
    v.panel_fill = DIALOG_BG;
    v.window_fill = Color32::WHITE;
    v.extreme_bg_color = LIST_BG;
    v.faint_bg_color = Color32::from_rgb(250, 250, 252);
    v.code_bg_color = Color32::from_rgb(243, 244, 246);
    v.hyperlink_color = LINK;
    v.selection.bg_fill = SEL_BG;
    v.selection.stroke = Stroke::new(1.0_f32, TEXT);
    v.window_rounding = Rounding::same(8.0);
    v.menu_rounding = Rounding::same(6.0);
    v.window_stroke = Stroke::new(1.0_f32, BORDER);
    v.window_shadow = egui::epaint::Shadow { offset: Vec2::new(0.0, 4.0), blur: 16.0, spread: 0.0, color: Color32::from_black_alpha(40) };
    v.popup_shadow = egui::epaint::Shadow { offset: Vec2::new(0.0, 2.0), blur: 10.0, spread: 0.0, color: Color32::from_black_alpha(35) };
    let text = Stroke::new(1.0_f32, TEXT);
    let r = Rounding::same(RADIUS);

    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    w.noninteractive.fg_stroke = text;
    w.noninteractive.rounding = r;

    w.inactive.weak_bg_fill = Color32::WHITE;
    w.inactive.bg_fill = Color32::WHITE;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(201, 206, 214));
    w.inactive.fg_stroke = text;
    w.inactive.rounding = r;
    w.inactive.expansion = 0.0;

    w.hovered.weak_bg_fill = Color32::from_rgb(242, 246, 252);
    w.hovered.bg_fill = Color32::WHITE;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(140, 165, 215));
    w.hovered.fg_stroke = text;
    w.hovered.rounding = r;
    w.hovered.expansion = 0.0;

    w.active.weak_bg_fill = Color32::from_rgb(226, 236, 252);
    w.active.bg_fill = Color32::from_rgb(226, 236, 252);
    w.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    w.active.fg_stroke = text;
    w.active.rounding = r;
    w.active.expansion = 0.0;

    w.open = w.active;

    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        let f = font_size;
        // controls scale with the text so nothing looks clipped at larger sizes
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(12.0, 4.0);
        s.spacing.interact_size = Vec2::new(40.0, (f + 11.0).max(24.0));
        s.spacing.combo_width = 160.0;
        s.spacing.icon_width = (f + 1.0).max(14.0);
        s.spacing.icon_width_inner = (f * 0.6).max(8.0);
        s.spacing.icon_spacing = 6.0;
        s.spacing.window_margin = egui::Margin::same(12.0);
        s.spacing.menu_margin = egui::Margin::same(5.0);
        s.text_styles = [
            (TextStyle::Small, FontId::new(f - 2.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(f, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(f, FontFamily::Proportional)),
            (TextStyle::Heading, FontId::new(f + 5.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(f, FontFamily::Monospace)),
        ]
        .into();
    });
}

/// Use the clean macOS UI font (Helvetica Neue); Tahoma, the classic Windows
/// dialog font, is still available in Settings › General.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let user = crate::settings::Settings::load().ui_font;
    let ui_candidates = [
        user.as_str(),
        "/System/Library/Fonts/HelveticaNeue.ttc",
        "/System/Library/Fonts/Helvetica.ttc",
        "/System/Library/Fonts/Supplemental/Tahoma.ttf",
        "/Library/Fonts/Tahoma.ttf",
        "/System/Library/Fonts/Supplemental/Verdana.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];
    let mono_candidates = [
        "/System/Library/Fonts/Menlo.ttc",
        "/System/Library/Fonts/Supplemental/Courier New.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
    ];
    if let Some(bytes) = ui_candidates.iter().filter(|p| !p.is_empty()).find_map(|p| std::fs::read(p).ok()) {
        fonts.font_data.insert("ui".into(), FontData::from_owned(bytes));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "ui".into());
    }
    if let Some(bytes) = mono_candidates.iter().find_map(|p| std::fs::read(p).ok()) {
        fonts.font_data.insert("mono".into(), FontData::from_owned(bytes));
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "mono".into());
    }
    // Tahoma / Menlo have no arrows or symbols (▾ ⬆ ✔ …), which then render as
    // empty boxes. Add the system symbol fonts as fallbacks right after them.
    let symbol_candidates = [
        ("sym_apple", "/System/Library/Fonts/Apple Symbols.ttf"),
        ("sym_unicode", "/System/Library/Fonts/Supplemental/Arial Unicode.ttf"),
        ("sym_dejavu", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
    ];
    let mut pos = 1;
    for (name, path) in symbol_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.into(), FontData::from_owned(bytes));
            for fam in [FontFamily::Proportional, FontFamily::Monospace] {
                let list = fonts.families.entry(fam).or_default();
                let at = pos.min(list.len());
                list.insert(at, name.into());
            }
            pos += 1;
        }
    }
    ctx.set_fonts(fonts);
}

/// A titled section: the title above a white, lightly bordered card
/// (TortoiseGit's group boxes, drawn the clean way).
pub fn group_box<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(2.0);
    if !title.is_empty() {
        ui.label(egui::RichText::new(title.trim_end_matches(':')).color(MUTED).strong());
        ui.add_space(-2.0);
    }
    egui::Frame::none()
        .fill(CARD_BG)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::same(6.0))
        .inner_margin(egui::Margin { left: 10.0, right: 10.0, top: 8.0, bottom: 9.0 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Table header cell: light band with a hairline underneath.
pub fn header_cell(ui: &mut egui::Ui, title: &str) {
    let r = ui.max_rect().expand2(Vec2::new(3.0, 1.0));
    ui.painter().rect_filled(r, 0.0, HEADER_BG);
    ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0_f32, ETCH));
    ui.label(egui::RichText::new(title).color(MUTED));
}

/// Hyperlink-style label, used for TortoiseGit's "Check: All None ..." links.
/// Underlined only on hover, which reads cleaner in rows of links.
pub fn link(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let id = ui.next_auto_id();
    let hovered = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let mut t = egui::RichText::new(text).color(LINK);
    if hovered {
        t = t.underline();
    }
    let r = ui.add(egui::Label::new(t).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.ctx().data_mut(|d| d.insert_temp(id, r.hovered()));
    r
}

/// Standard 75x23 dialog button.
/// Windows-style minimum button size (75x23 at 9pt), scaled with the font.
pub fn button_size(ui: &egui::Ui) -> Vec2 {
    let h = ui.spacing().interact_size.y.max(24.0);
    Vec2::new((h * 3.0).max(76.0), h)
}

pub fn button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let sz = button_size(ui);
    ui.add(egui::Button::new(text).min_size(sz))
}

pub fn button_enabled(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let sz = button_size(ui);
    ui.add_enabled(enabled, egui::Button::new(text).min_size(sz))
}

/// Default button: filled with the accent colour.
pub fn default_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    primary_button(ui, true, text)
}

/// Primary (default) action button, filled blue with white text.
pub fn primary_button(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let sz = button_size(ui);
    let t = egui::RichText::new(text).color(if enabled { Color32::WHITE } else { Color32::from_rgb(245, 247, 250) });
    let fill = if enabled { ACCENT } else { Color32::from_rgb(160, 185, 235) };
    ui.add_enabled(enabled, egui::Button::new(t).min_size(sz).fill(fill).stroke(Stroke::new(1.0_f32, if enabled { ACCENT_DARK } else { fill })))
}

/// List text colours TortoiseGit uses for each status.
pub fn status_color(s: FileStatus) -> Color32 {
    match s {
        FileStatus::Modified | FileStatus::TypeChanged => Color32::from_rgb(30, 64, 175),
        FileStatus::Added | FileStatus::Copied => Color32::from_rgb(126, 34, 206),
        FileStatus::Deleted => Color32::from_rgb(153, 27, 27),
        FileStatus::Renamed => Color32::from_rgb(126, 34, 206),
        FileStatus::Conflicted => Color32::from_rgb(220, 38, 38),
        FileStatus::Unversioned | FileStatus::Ignored => Color32::from_rgb(100, 106, 115),
    }
}

pub fn action_color(a: char) -> Color32 {
    match a {
        'A' | 'C' => status_color(FileStatus::Added),
        'D' => status_color(FileStatus::Deleted),
        'R' => status_color(FileStatus::Renamed),
        _ => status_color(FileStatus::Modified),
    }
}

pub fn action_label(a: char) -> &'static str {
    match a {
        'A' => "Added",
        'D' => "Deleted",
        'R' => "Renamed",
        'C' => "Copied",
        'T' => "Type changed",
        _ => "Modified",
    }
}

/// Overlay-style status badge, like the icons TortoiseGit puts on Explorer icons.
pub fn status_icon(ui: &mut egui::Ui, s: Option<FileStatus>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
    paint_badge(ui.painter(), rect, s);
}

pub fn paint_badge(p: &egui::Painter, rect: Rect, s: Option<FileStatus>) {
    let c = rect.center();
    let r = rect.width() / 2.0 - 0.5;
    let white = Stroke::new(1.8_f32, Color32::WHITE);
    let (fill, kind) = match s {
        None => (Color32::from_rgb(40, 170, 40), 'n'),
        Some(FileStatus::Modified) | Some(FileStatus::TypeChanged) => (Color32::from_rgb(220, 30, 30), 'm'),
        Some(FileStatus::Added) | Some(FileStatus::Copied) => (Color32::from_rgb(30, 100, 220), 'a'),
        Some(FileStatus::Deleted) => (Color32::from_rgb(200, 20, 20), 'd'),
        Some(FileStatus::Renamed) => (Color32::from_rgb(130, 50, 170), 'r'),
        Some(FileStatus::Conflicted) => (Color32::from_rgb(240, 190, 0), 'c'),
        Some(FileStatus::Unversioned) => (Color32::from_rgb(130, 130, 130), 'u'),
        Some(FileStatus::Ignored) => (Color32::from_rgb(170, 170, 170), 'i'),
    };
    p.circle_filled(c, r, fill);
    p.circle_stroke(c, r, Stroke::new(1.0_f32, fill.gamma_multiply(0.6)));
    let d = r * 0.5;
    match kind {
        'n' => {
            p.line_segment([c + Vec2::new(-d, 0.0), c + Vec2::new(-d * 0.2, d * 0.8)], white);
            p.line_segment([c + Vec2::new(-d * 0.2, d * 0.8), c + Vec2::new(d, -d * 0.7)], white);
        }
        'm' | 'c' => {
            p.line_segment([c + Vec2::new(0.0, -d * 1.1), c + Vec2::new(0.0, d * 0.3)], white);
            p.circle_filled(c + Vec2::new(0.0, d * 0.95), 1.1, Color32::WHITE);
        }
        'a' => {
            p.line_segment([c + Vec2::new(-d, 0.0), c + Vec2::new(d, 0.0)], white);
            p.line_segment([c + Vec2::new(0.0, -d), c + Vec2::new(0.0, d)], white);
        }
        'd' => {
            p.line_segment([c + Vec2::new(-d, -d), c + Vec2::new(d, d)], white);
            p.line_segment([c + Vec2::new(-d, d), c + Vec2::new(d, -d)], white);
        }
        'r' => {
            p.line_segment([c + Vec2::new(-d, 0.0), c + Vec2::new(d, 0.0)], white);
            p.line_segment([c + Vec2::new(d * 0.3, -d * 0.6), c + Vec2::new(d, 0.0)], white);
            p.line_segment([c + Vec2::new(d * 0.3, d * 0.6), c + Vec2::new(d, 0.0)], white);
        }
        'u' => {
            let g = p.layout_no_wrap("?".into(), FontId::proportional(r * 1.6), Color32::WHITE);
            let sz = g.size();
            p.galley(c - sz / 2.0, g, Color32::WHITE);
        }
        _ => {
            p.line_segment([c + Vec2::new(-d, 0.0), c + Vec2::new(d, 0.0)], white);
        }
    }
}

/// Colour-coded branch/tag label as drawn in TortoiseGit's log message column.
pub fn ref_label(ui: &mut egui::Ui, r: &RefLabel) {
    // same colour meaning as TortoiseGit (HEAD red, branches orange, tags yellow), softened
    let (fill, text) = match r.kind {
        RefKind::Head => (Color32::from_rgb(239, 68, 68), Color32::WHITE),
        RefKind::Local => (Color32::from_rgb(253, 186, 116), Color32::from_rgb(67, 20, 7)),
        RefKind::Remote => (Color32::from_rgb(255, 237, 213), Color32::from_rgb(124, 45, 18)),
        RefKind::Tag => (Color32::from_rgb(254, 240, 138), Color32::from_rgb(66, 32, 6)),
        RefKind::Stash => (Color32::from_rgb(156, 163, 175), Color32::WHITE),
    };
    let font = FontId::proportional(ui.text_style_height(&TextStyle::Body) - 2.0);
    let g = ui.painter().layout_no_wrap(r.name.clone(), font, text);
    let size = g.size() + Vec2::new(10.0, 2.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect(rect, Rounding::same(size.y / 2.0), fill, Stroke::new(1.0_f32, fill.gamma_multiply(0.75)));
    ui.painter().galley(rect.min + Vec2::new(5.0, 1.0), g, text);
}

/// White box with a light border used as the background for list views.
pub fn list_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(LIST_BG)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::same(4.0))
        .inner_margin(egui::Margin::same(2.0))
}

pub fn fmt_time(t: i64) -> String {
    use chrono::{Local, TimeZone};
    Local.timestamp_opt(t, 0).single().map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default()
}


/// Tree-view expander triangle, drawn rather than taken from a font.
pub fn tree_arrow(ui: &mut egui::Ui, open: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(12.0, 12.0), egui::Sense::hover());
    let c = rect.center();
    let col = Color32::from_rgb(90, 90, 90);
    let pts = if open {
        vec![c + Vec2::new(-4.0, -2.0), c + Vec2::new(4.0, -2.0), c + Vec2::new(0.0, 3.0)]
    } else {
        vec![c + Vec2::new(-2.0, -4.0), c + Vec2::new(3.0, 0.0), c + Vec2::new(-2.0, 4.0)]
    };
    ui.painter().add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
}

/// Width of `s` in the body font, for sizing table columns to their headers.
pub fn text_w(ui: &egui::Ui, s: &str) -> f32 {
    let font = TextStyle::Body.resolve(ui.style());
    ui.fonts(|f| f.layout_no_wrap(s.to_string(), font, Color32::BLACK).size().x)
}

/// Column width that fits the header and the widest sample value, plus padding.
pub fn col_w(ui: &egui::Ui, header: &str, samples: &[&str]) -> f32 {
    let mut w = text_w(ui, header);
    for s in samples {
        w = w.max(text_w(ui, s));
    }
    w + 18.0
}
