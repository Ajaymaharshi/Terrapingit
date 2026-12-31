//! TerrapinGit's look: TortoiseGit's layouts, drawn the way a Mac app is.
//!
//! Follows Apple's design guidance (the "apple-design" skill, distilled from
//! WWDC's design talks): the system font with size-specific tracking, macOS
//! system colours, controls that react on press rather than release, the
//! default button on the right with a round Help button at the bottom left,
//! Finder-style striped lists, and animation that respects the Reduce Motion
//! and Increase Contrast accessibility settings.

use crate::git::{FileStatus, RefKind, RefLabel};
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Rect, Rounding, Stroke, TextStyle, Vec2};
use std::sync::OnceLock;

// ---- macOS system colours (light appearance)
/// windowBackgroundColor
pub const DIALOG_BG: Color32 = Color32::from_rgb(0xec, 0xec, 0xec);
/// controlBackgroundColor / textBackgroundColor
pub const LIST_BG: Color32 = Color32::WHITE;
pub const CARD_BG: Color32 = Color32::WHITE;
/// separatorColor (black at 10%) on white
pub const BORDER: Color32 = Color32::from_rgb(0xe5, 0xe5, 0xe5);
pub const ETCH: Color32 = BORDER;
/// systemGray4: control edges, progress track
pub const BORDER_CONTROL: Color32 = Color32::from_rgb(0xd1, 0xd1, 0xd6);
pub const HEADER_BG: Color32 = Color32::WHITE;
/// labelColor (black at 85%) and secondaryLabelColor
pub const TEXT: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const MUTED: Color32 = Color32::from_rgb(0x6e, 0x6e, 0x73);
/// systemBlue (controlAccentColor) and its pressed shade
pub const ACCENT: Color32 = Color32::from_rgb(0x00, 0x7a, 0xff);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0x00, 0x62, 0xcc);
/// linkColor
pub const LINK: Color32 = Color32::from_rgb(0x00, 0x68, 0xda);
/// systemGreen / systemRed / systemOrange / systemPurple / systemGray
pub const SUCCESS: Color32 = Color32::from_rgb(0x28, 0xcd, 0x41);
pub const ERROR: Color32 = Color32::from_rgb(0xff, 0x3b, 0x30);
pub const ORANGE: Color32 = Color32::from_rgb(0xff, 0x95, 0x00);
pub const PURPLE: Color32 = Color32::from_rgb(0xaf, 0x52, 0xde);
pub const GRAY: Color32 = Color32::from_rgb(0x8e, 0x8e, 0x93);
/// The accessible (darker) variants, for coloured text on white
pub const TEXT_SUCCESS: Color32 = Color32::from_rgb(0x24, 0x8a, 0x3d);
pub const TEXT_ERROR: Color32 = Color32::from_rgb(0xd7, 0x00, 0x15);
pub const TEXT_BLUE: Color32 = Color32::from_rgb(0x00, 0x40, 0xdd);
pub const TEXT_PURPLE: Color32 = Color32::from_rgb(0x89, 0x44, 0xab);
pub const TEXT_ORANGE: Color32 = Color32::from_rgb(0xc9, 0x34, 0x00);
/// Tinted fills (system colour at ~15% over white)
pub const ERROR_MUTED: Color32 = Color32::from_rgb(0xff, 0xe1, 0xdf);
pub const SUCCESS_MUTED: Color32 = Color32::from_rgb(0xdc, 0xf6, 0xe0);
pub const BLUE_MUTED: Color32 = Color32::from_rgb(0xd9, 0xeb, 0xff);
pub const YELLOW_MUTED: Color32 = Color32::from_rgb(0xff, 0xf5, 0xcc);
/// Selected rows / items: the accent, lightly tinted
pub const SEL_BG: Color32 = Color32::from_rgb(0xd3, 0xe6, 0xff);
/// For charts
pub const CHART: Color32 = ACCENT;

/// Corner radii: checkboxes, push buttons and fields, grouped boxes
pub const RADIUS: f32 = 5.0;
pub const RADIUS_ELEMENT: f32 = 6.0;
pub const RADIUS_CONTAINER: f32 = 10.0;
/// Push button height (macOS "large" control size)
pub const ELEMENT_H: f32 = 26.0;

/// Accessibility settings read once from macOS (System Settings ›
/// Accessibility › Display): Reduce Motion and Increase Contrast.
#[derive(Clone, Copy, Default)]
pub struct A11y {
    pub reduce_motion: bool,
    pub increase_contrast: bool,
}

pub fn a11y() -> A11y {
    static A: OnceLock<A11y> = OnceLock::new();
    *A.get_or_init(|| {
        #[cfg(target_os = "macos")]
        {
            let read = |k: &str| {
                std::process::Command::new("defaults")
                    .args(["read", "com.apple.universalaccess", k])
                    .output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "1")
                    .unwrap_or(false)
            };
            A11y { reduce_motion: read("reduceMotion"), increase_contrast: read("increaseContrast") }
        }
        #[cfg(not(target_os = "macos"))]
        {
            A11y::default()
        }
    })
}

/// Animation length, or zero when Reduce Motion is on.
pub fn anim(seconds: f32) -> f32 {
    if a11y().reduce_motion {
        0.0
    } else {
        seconds
    }
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}
pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}

/// SF Pro's size-specific tracking (Apple's tracking table, in points):
/// small text opens up, large text tightens.
pub fn tracking(size: f32) -> f32 {
    match size.round() as i32 {
        ..=10 => 0.12,
        11 => 0.06,
        12 => 0.0,
        13 => -0.08,
        14 => -0.15,
        15 => -0.23,
        16 => -0.31,
        17..=19 => -0.43,
        _ => -0.45,
    }
}

/// A heading: semibold, tight tracking.
pub fn title(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).size(size).family(semibold()).extra_letter_spacing(tracking(size))
}

pub fn apply(ctx: &egui::Context, font_size: f32) {
    install_fonts(ctx);
    let hc = a11y().increase_contrast;
    let mut v = egui::Visuals::light();
    v.override_text_color = Some(if hc { Color32::BLACK } else { TEXT });
    v.panel_fill = DIALOG_BG;
    v.window_fill = Color32::WHITE;
    v.extreme_bg_color = LIST_BG;
    // Finder's alternating row colour
    v.faint_bg_color = Color32::from_rgb(0xf4, 0xf5, 0xf5);
    v.code_bg_color = Color32::from_rgb(0xf5, 0xf5, 0xf7);
    v.hyperlink_color = LINK;
    v.warn_fg_color = TEXT_ORANGE;
    v.error_fg_color = TEXT_ERROR;
    v.selection.bg_fill = SEL_BG;
    // the keyboard focus ring and selected-item text
    v.selection.stroke = Stroke::new(2.0_f32, ACCENT_DARK);
    v.text_cursor.stroke = Stroke::new(1.5_f32, ACCENT);
    v.window_rounding = Rounding::same(RADIUS_CONTAINER);
    v.menu_rounding = Rounding::same(7.0);
    v.window_stroke = Stroke::new(1.0_f32, Color32::from_black_alpha(0x26));
    v.window_shadow = egui::epaint::Shadow { offset: Vec2::new(0.0, 8.0), blur: 24.0, spread: 0.0, color: Color32::from_black_alpha(0x40) };
    v.popup_shadow = egui::epaint::Shadow { offset: Vec2::new(0.0, 4.0), blur: 14.0, spread: 0.0, color: Color32::from_black_alpha(0x33) };
    v.striped = true;
    let text = Stroke::new(1.0_f32, if hc { Color32::BLACK } else { TEXT });
    let edge = Color32::from_black_alpha(if hc { 0x80 } else { 0x33 });
    let r = Rounding::same(RADIUS_ELEMENT);

    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, if hc { Color32::from_rgb(0x9a, 0x9a, 0x9a) } else { BORDER });
    w.noninteractive.fg_stroke = text;
    w.noninteractive.rounding = r;

    // push buttons and fields: white with a hairline edge
    w.inactive.weak_bg_fill = Color32::WHITE;
    w.inactive.bg_fill = Color32::WHITE;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, edge);
    w.inactive.fg_stroke = text;
    w.inactive.rounding = r;
    w.inactive.expansion = 0.0;

    // macOS buttons barely react to hover; menus and lists need a visible row
    w.hovered.weak_bg_fill = Color32::from_rgb(0xee, 0xee, 0xef);
    w.hovered.bg_fill = Color32::WHITE;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, edge);
    w.hovered.fg_stroke = text;
    w.hovered.rounding = r;
    w.hovered.expansion = 0.0;

    // feedback the instant the pointer goes down
    w.active.weak_bg_fill = Color32::from_rgb(0xdc, 0xdc, 0xdd);
    w.active.bg_fill = Color32::from_rgb(0xdc, 0xdc, 0xdd);
    w.active.bg_stroke = Stroke::new(1.0_f32, edge);
    w.active.fg_stroke = text;
    w.active.rounding = r;
    w.active.expansion = 0.0;

    w.open = w.hovered;

    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        let f = font_size;
        // 4-point grid; 8 between controls, 20 around a window's content
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.button_padding = Vec2::new(12.0, 4.0);
        s.spacing.interact_size = Vec2::new(40.0, (f + 11.0).max(24.0));
        s.spacing.combo_width = 160.0;
        s.spacing.icon_width = 14.0;
        s.spacing.icon_width_inner = 8.0;
        s.spacing.icon_spacing = 6.0;
        s.spacing.window_margin = egui::Margin::same(16.0);
        s.spacing.menu_margin = egui::Margin::same(5.0);
        // macOS text styles: body 13, callout 12, footnote 10, title 17
        s.text_styles = [
            (TextStyle::Small, FontId::new((f - 2.0).max(10.0), FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(f, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(f, FontFamily::Proportional)),
            (TextStyle::Heading, FontId::new(f + 4.0, semibold())),
            (TextStyle::Monospace, FontId::new(f - 1.0, FontFamily::Monospace)),
        ]
        .into();
        // Reduce Motion: no hover fades, no animated scrolling
        if a11y().reduce_motion {
            s.animation_time = 0.0;
            s.scroll_animation = egui::style::ScrollAnimation::none();
        } else {
            s.animation_time = 0.1;
        }
    });
}

/// Faces of a font file (a .ttc holds several) with their weight.
fn faces(bytes: &[u8]) -> Vec<(u32, u16, bool)> {
    let n = ttf_parser::fonts_in_collection(bytes).unwrap_or(1);
    (0..n)
        .filter_map(|i| ttf_parser::Face::parse(bytes, i).ok().map(|f| (i, f.weight().to_number(), f.is_italic())))
        .collect()
}

/// Load the face of `path` closest to `weight` (upright). None if missing.
fn load_weight(path: &str, weight: u16) -> Option<FontData> {
    let bytes = std::fs::read(path).ok()?;
    let (idx, w, _) = faces(&bytes).into_iter().filter(|f| !f.2).min_by_key(|f| (f.1 as i32 - weight as i32).abs())?;
    if (w as i32 - weight as i32).abs() > 150 {
        return None;
    }
    let mut d = FontData::from_owned(bytes);
    d.index = idx;
    Some(d)
}

/// Apple's system font. SF Pro's static faces when installed (they ship with
/// Apple's developer fonts); otherwise the system's SF (regular) with
/// Helvetica Neue's medium / bold faces for emphasis. Figtree (embedded)
/// is the fallback away from macOS.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let embedded = |b: &'static [u8]| FontData::from_static(b);

    let pick = |cands: &[(&str, u16)]| cands.iter().find_map(|(p, w)| load_weight(p, *w));
    let regular = pick(&[
        ("/Library/Fonts/SF-Pro-Text-Regular.otf", 400),
        ("/System/Library/Fonts/SFNS.ttf", 400),
        ("/System/Library/Fonts/HelveticaNeue.ttc", 400),
    ])
    .unwrap_or_else(|| embedded(include_bytes!("../assets/fonts/figtree-400-latin.ttf")));
    let med = pick(&[("/Library/Fonts/SF-Pro-Text-Medium.otf", 500), ("/System/Library/Fonts/HelveticaNeue.ttc", 500)])
        .unwrap_or_else(|| embedded(include_bytes!("../assets/fonts/figtree-500-latin.ttf")));
    let semi = pick(&[
        ("/Library/Fonts/SF-Pro-Text-Semibold.otf", 600),
        ("/System/Library/Fonts/HelveticaNeue.ttc", 600),
        ("/System/Library/Fonts/HelveticaNeue.ttc", 700),
    ])
    .unwrap_or_else(|| embedded(include_bytes!("../assets/fonts/figtree-600-latin.ttf")));
    fonts.font_data.insert("ui".into(), regular);
    fonts.font_data.insert("ui-medium".into(), med);
    fonts.font_data.insert("ui-semibold".into(), semi);
    fonts.font_data.insert("ui-ext".into(), embedded(include_bytes!("../assets/fonts/figtree-400-ext.ttf")));

    // a font file chosen in Settings › General replaces the system font for body text
    let user = crate::settings::Settings::load().ui_font;
    let mut body: Vec<String> = vec![];
    if let Some(bytes) = (!user.is_empty()).then(|| std::fs::read(&user).ok()).flatten() {
        fonts.font_data.insert("user".into(), FontData::from_owned(bytes));
        body.push("user".into());
    }
    body.extend(["ui".to_string(), "ui-ext".to_string()]);

    // SF Mono, then Menlo
    let mono_candidates = [
        "/System/Library/Fonts/SFNSMono.ttf",
        "/System/Library/Fonts/Menlo.ttc",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
    ];
    let mut mono: Vec<String> = vec![];
    if let Some(d) = mono_candidates.iter().find_map(|p| load_weight(p, 400)) {
        fonts.font_data.insert("mono".into(), d);
        mono.push("mono".into());
    }

    // fallbacks: symbols and arrows (▾ ⬆ ✔ …), then egui's emoji fonts
    let mut fallback: Vec<String> = vec![];
    for (name, path) in [
        ("sym_apple", "/System/Library/Fonts/Apple Symbols.ttf"),
        ("sym_unicode", "/System/Library/Fonts/Supplemental/Arial Unicode.ttf"),
        ("sym_dejavu", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.into(), FontData::from_owned(bytes));
            fallback.push(name.into());
        }
    }
    let defaults_prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let defaults_mono = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let chain = |first: Vec<String>, rest: &[String]| -> Vec<String> {
        let mut v = first;
        for f in ["ui-ext".to_string()].iter().chain(fallback.iter()).chain(rest.iter()) {
            if !v.contains(f) {
                v.push(f.clone());
            }
        }
        v
    };
    fonts.families.insert(FontFamily::Proportional, chain(body, &defaults_prop));
    fonts.families.insert(medium(), chain(vec!["ui-medium".into()], &defaults_prop));
    fonts.families.insert(semibold(), chain(vec!["ui-semibold".into()], &defaults_prop));
    fonts.families.insert(FontFamily::Monospace, chain(mono, &defaults_mono));
    ctx.set_fonts(fonts);
}

/// A titled group, like System Settings' grouped forms: a semibold caption
/// above a white rounded box.
pub fn group_box<R>(ui: &mut egui::Ui, title_text: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(4.0);
    if !title_text.is_empty() {
        let size = ui.text_style_height(&TextStyle::Body);
        ui.label(title(title_text.trim_end_matches(':'), size.round().min(13.0)).color(TEXT));
        ui.add_space(-3.0);
    }
    egui::Frame::none()
        .fill(CARD_BG)
        .stroke(Stroke::new(1.0_f32, Color32::from_black_alpha(if a11y().increase_contrast { 0x66 } else { 0x14 })))
        .rounding(Rounding::same(RADIUS_CONTAINER))
        .inner_margin(egui::Margin { left: 12.0, right: 12.0, top: 10.0, bottom: 10.0 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Table header, as in Finder's list view: secondary-label text, hairline below.
pub fn header_cell(ui: &mut egui::Ui, title_text: &str) {
    let r = ui.max_rect().expand2(Vec2::new(3.0, 1.0));
    ui.painter().rect_filled(r, 0.0, HEADER_BG);
    ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0_f32, BORDER));
    let size = (ui.text_style_height(&TextStyle::Body) - 1.0).round();
    ui.label(egui::RichText::new(title_text).size(size).family(medium()).color(MUTED).extra_letter_spacing(tracking(size)));
}

/// Capsule label (a tinted fill with dark text, like macOS tags and tokens).
pub fn badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) -> egui::Response {
    let size = (ui.text_style_height(&TextStyle::Body) - 2.0).round().max(10.0);
    let mut job = egui::text::LayoutJob::default();
    job.append(text, 0.0, egui::TextFormat { font_id: FontId::new(size, medium()), color: fg, extra_letter_spacing: tracking(size), ..Default::default() });
    let g = ui.painter().layout_job(job);
    let dims = Vec2::new(g.size().x + 14.0, (g.size().y + 3.0).max(18.0));
    let (rect, resp) = ui.allocate_exact_size(dims, egui::Sense::hover());
    ui.painter().rect_filled(rect, Rounding::same(dims.y / 2.0), bg);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, fg);
    resp
}

/// macOS checkbox: a rounded square that fills with the accent when checked.
pub fn checkbox(ui: &mut egui::Ui, value: &mut bool, text: impl Into<egui::WidgetText>) -> egui::Response {
    let enabled = ui.is_enabled();
    let text: egui::WidgetText = text.into();
    let galley = text.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Body);
    let box_s = 14.0;
    let h = ui.spacing().interact_size.y.max(galley.size().y);
    // a box with no label still keeps a little air after it (list rows)
    let width = box_s + if galley.size().x > 0.0 { 6.0 + galley.size().x } else { 6.0 };
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(width, h), egui::Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, *value, galley.text()));
    let t = ui.ctx().animate_bool_with_time(resp.id, *value, anim(0.12));
    let b = Rect::from_center_size(egui::pos2(rect.left() + box_s / 2.0, rect.center().y), Vec2::splat(box_s));
    let p = ui.painter();
    let pressed = resp.is_pointer_button_down_on();
    let fill = if pressed && !*value { Color32::from_rgb(0xe4, 0xe4, 0xe6) } else { Color32::WHITE };
    p.rect(b, 3.5, fill, Stroke::new(1.0_f32, Color32::from_black_alpha(if a11y().increase_contrast { 0x99 } else { 0x40 })));
    if t > 0.0 {
        let acc = if !enabled { GRAY } else if pressed { ACCENT_DARK } else { ACCENT };
        p.rect_filled(b, 3.5, acc.gamma_multiply(t));
        // the check draws in as it fills
        let pts = [b.left_center() + Vec2::new(3.2, 0.3), b.center() + Vec2::new(-1.0, 3.0), b.right_top() + Vec2::new(-3.2, 3.6)];
        let mid = pts[1];
        let end = pts[1] + (pts[2] - pts[1]) * t;
        let st = Stroke::new(1.8_f32, Color32::WHITE.gamma_multiply(t));
        p.line_segment([pts[0], mid], st);
        p.line_segment([mid, end], st);
    }
    if resp.has_focus() {
        p.rect_stroke(b.expand(2.0), 5.0, ui.visuals().selection.stroke);
    }
    let col = if enabled { ui.visuals().text_color() } else { GRAY };
    p.galley(egui::pos2(b.right() + 6.0, rect.center().y - galley.size().y / 2.0), galley, col);
    resp
}

/// macOS radio button: an accent disc with a white centre when selected.
pub fn radio(ui: &mut egui::Ui, selected: bool, text: impl Into<egui::WidgetText>) -> egui::Response {
    let enabled = ui.is_enabled();
    let text: egui::WidgetText = text.into();
    let galley = text.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Body);
    let d = 14.0;
    let h = ui.spacing().interact_size.y.max(galley.size().y);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(d + 6.0 + galley.size().x, h), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, enabled, selected, galley.text()));
    let t = ui.ctx().animate_bool_with_time(resp.id, selected, anim(0.12));
    let c = egui::pos2(rect.left() + d / 2.0, rect.center().y);
    let p = ui.painter();
    let pressed = resp.is_pointer_button_down_on();
    p.circle(c, d / 2.0, if pressed && !selected { Color32::from_rgb(0xe4, 0xe4, 0xe6) } else { Color32::WHITE }, Stroke::new(1.0_f32, Color32::from_black_alpha(if a11y().increase_contrast { 0x99 } else { 0x40 })));
    if t > 0.0 {
        let acc = if !enabled { GRAY } else if pressed { ACCENT_DARK } else { ACCENT };
        p.circle_filled(c, d / 2.0, acc.gamma_multiply(t));
        p.circle_filled(c, 2.8 * t.max(0.4), Color32::WHITE.gamma_multiply(t));
    }
    if resp.has_focus() {
        p.circle_stroke(c, d / 2.0 + 2.0, ui.visuals().selection.stroke);
    }
    let col = if enabled { ui.visuals().text_color() } else { GRAY };
    p.galley(egui::pos2(c.x + d / 2.0 + 6.0, rect.center().y - galley.size().y / 2.0), galley, col);
    resp
}

pub fn radio_value<V: PartialEq>(ui: &mut egui::Ui, current: &mut V, alt: V, text: impl Into<egui::WidgetText>) -> egui::Response {
    let mut r = radio(ui, *current == alt, text);
    if r.clicked() && *current != alt {
        *current = alt;
        r.mark_changed();
    }
    r
}

/// Round "?" Help button, at the bottom left of a dialog as on macOS.
pub fn help_button(ui: &mut egui::Ui) -> egui::Response {
    let d = 22.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(d), egui::Sense::click());
    let p = ui.painter();
    let fill = if resp.is_pointer_button_down_on() { Color32::from_rgb(0xdc, 0xdc, 0xdd) } else { Color32::WHITE };
    p.circle(rect.center(), d / 2.0, fill, Stroke::new(1.0_f32, Color32::from_black_alpha(0x33)));
    p.text(rect.center(), egui::Align2::CENTER_CENTER, "?", FontId::new(13.0, semibold()), TEXT);
    resp.on_hover_text("Help")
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

/// Push button size: 26 high, at least 80 wide (Apple's minimum for dialog buttons).
pub fn button_size(ui: &egui::Ui) -> Vec2 {
    let h = ui.spacing().interact_size.y.max(ELEMENT_H);
    Vec2::new(80.0, h)
}

fn push(ui: &mut egui::Ui, enabled: bool, text: egui::RichText, fill: Option<(Color32, Color32)>) -> egui::Response {
    let sz = button_size(ui);
    let id = ui.next_auto_id();
    let pressed = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let mut b = egui::Button::new(text).min_size(sz).rounding(RADIUS_ELEMENT);
    if let Some((normal, down)) = fill {
        b = b.fill(if pressed { down } else { normal }).stroke(Stroke::NONE);
    }
    let r = ui.add_enabled(enabled, b);
    ui.ctx().data_mut(|d| d.insert_temp(id, r.is_pointer_button_down_on()));
    // a faint lower edge, the way light catches a macOS push button
    if fill.is_none() && enabled {
        let rr = r.rect.shrink2(Vec2::new(RADIUS_ELEMENT, 0.0));
        ui.painter().line_segment([rr.left_bottom() + Vec2::new(0.0, 0.5), rr.right_bottom() + Vec2::new(0.0, 0.5)], Stroke::new(1.0_f32, Color32::from_black_alpha(0x14)));
    }
    r
}

/// Regular push button.
pub fn button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    push(ui, true, egui::RichText::new(text), None)
}

pub fn button_enabled(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    push(ui, enabled, egui::RichText::new(text), None)
}

/// Default button (Return): filled with the accent colour.
pub fn default_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    primary_button(ui, true, text)
}

pub fn primary_button(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    if !enabled {
        return push(ui, false, egui::RichText::new(text), None);
    }
    push(ui, true, egui::RichText::new(text).color(Color32::WHITE), Some((ACCENT, ACCENT_DARK)))
}

/// Destructive action (Abort, Discard): red text, as macOS alerts do.
pub fn destructive_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    push(ui, true, egui::RichText::new(text).color(TEXT_ERROR), None)
}

/// List text colours TortoiseGit uses for each status.
pub fn status_color(s: FileStatus) -> Color32 {
    match s {
        // TortoiseGit's meanings in the accessible system colours
        FileStatus::Modified | FileStatus::TypeChanged => TEXT_BLUE,
        FileStatus::Added | FileStatus::Copied => TEXT_PURPLE,
        FileStatus::Deleted => Color32::from_rgb(0x9b, 0x00, 0x0f),
        FileStatus::Renamed => TEXT_PURPLE,
        FileStatus::Conflicted => TEXT_ERROR,
        FileStatus::Unversioned | FileStatus::Ignored => MUTED,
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
        // TortoiseGit's overlay meanings in macOS system colours
        None => (SUCCESS, 'n'),
        Some(FileStatus::Modified) | Some(FileStatus::TypeChanged) => (ERROR, 'm'),
        Some(FileStatus::Added) | Some(FileStatus::Copied) => (ACCENT, 'a'),
        Some(FileStatus::Deleted) => (ERROR, 'd'),
        Some(FileStatus::Renamed) => (PURPLE, 'r'),
        Some(FileStatus::Conflicted) => (ORANGE, 'c'),
        Some(FileStatus::Unversioned) => (GRAY, 'u'),
        Some(FileStatus::Ignored) => (Color32::from_rgb(0xc7, 0xc7, 0xcc), 'i'),
    };
    p.circle_filled(c, r, fill);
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

/// Branch / tag label in the log: a tinted capsule. Colours keep
/// TortoiseGit's meaning: HEAD red, local branches orange, remote branches
/// pale orange, tags yellow, stash grey.
pub fn ref_label(ui: &mut egui::Ui, r: &RefLabel) {
    let (bg, fg) = match r.kind {
        RefKind::Head => (ERROR, Color32::WHITE),
        RefKind::Local => (Color32::from_rgb(0xff, 0xe4, 0xbf), TEXT_ORANGE),
        RefKind::Remote => (Color32::from_rgb(0xff, 0xf1, 0xe0), TEXT_ORANGE),
        RefKind::Tag => (YELLOW_MUTED, Color32::from_rgb(0x8a, 0x62, 0x00)),
        RefKind::Stash => (Color32::from_rgb(0xe5, 0xe5, 0xea), Color32::from_rgb(0x48, 0x48, 0x4a)),
    };
    badge(ui, &r.name, bg, fg);
}

/// Background for list views: white, hairline edge, gently rounded.
pub fn list_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(LIST_BG)
        .stroke(Stroke::new(1.0_f32, Color32::from_black_alpha(if a11y().increase_contrast { 0x66 } else { 0x1f })))
        .rounding(Rounding::same(RADIUS_ELEMENT))
        .inner_margin(egui::Margin::same(3.0))
}

pub fn fmt_time(t: i64) -> String {
    use chrono::{Local, TimeZone};
    Local.timestamp_opt(t, 0).single().map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default()
}


/// Tree-view expander triangle, drawn rather than taken from a font.
pub fn tree_arrow(ui: &mut egui::Ui, open: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(12.0, 12.0), egui::Sense::hover());
    let c = rect.center();
    let col = MUTED;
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
