//! Colours and small building blocks, so that every part of the window looks the same.

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Slider, Stroke};
use std::ops::RangeInclusive;

// The three brand colours. The phone app and the icon use them too.
const INK: Color32 = Color32::from_rgb(20, 23, 31);
const PAPER: Color32 = Color32::from_rgb(247, 244, 238);
/// Only for what is live, chosen or needs attention. Text on it is always `INK`.
const CORAL: Color32 = Color32::from_rgb(244, 81, 44);

/// Every other shade is a mix of `INK` and `PAPER`.
struct Shades {
    back: Color32,
    panel: Color32,
    card: Color32,
    control: Color32,
    hover: Color32,
    pressed: Color32,
    dim: Color32,
    text: Color32,
}

impl Shades {
    fn new(dark: bool) -> Self {
        let (from, to) = if dark { (INK, PAPER) } else { (PAPER, INK) };
        let mix = |part: f32| from.lerp_to_gamma(to, part);
        let [back, panel, card] = if dark {
            [0.0, 0.04, 0.08]
        } else {
            [0.09, 0.045, 0.0]
        };
        Self {
            back: mix(back),
            panel: mix(panel),
            card: mix(card),
            control: mix(if dark { 0.17 } else { 0.13 }),
            hover: mix(if dark { 0.25 } else { 0.2 }),
            pressed: mix(0.33),
            dim: mix(0.68),
            text: to,
        }
    }

    fn of(ui: &egui::Ui) -> Self {
        Self::new(ui.visuals().dark_mode)
    }
}

/// For text that matters less.
pub fn dim(ui: &egui::Ui) -> Color32 {
    Shades::of(ui).dim
}

/// `None` follows the system.
pub fn set_dark(ctx: &egui::Context, dark: Option<bool>) {
    ctx.set_theme(match dark {
        None => egui::ThemePreference::System,
        Some(true) => egui::ThemePreference::Dark,
        Some(false) => egui::ThemePreference::Light,
    });
}

pub fn apply(ctx: &egui::Context) {
    for (theme, dark) in [(egui::Theme::Dark, true), (egui::Theme::Light, false)] {
        ctx.style_mut_of(theme, |style| set_style(style, &Shades::new(dark)));
    }
}

fn set_style(style: &mut egui::Style, c: &Shades) {
    use egui::{FontFamily::Proportional, FontId, TextStyle};
    for (text, size) in [
        (TextStyle::Body, 14.5),
        (TextStyle::Button, 14.5),
        (TextStyle::Small, 12.5),
    ] {
        style
            .text_styles
            .insert(text, FontId::new(size, Proportional));
    }
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.slider_rail_height = 5.0;

    let v = &mut style.visuals;
    v.panel_fill = c.panel;
    v.window_fill = c.panel;
    v.window_corner_radius = CornerRadius::same(14);
    v.window_stroke = Stroke::new(1.0, c.control);
    v.extreme_bg_color = c.back;
    v.slider_trailing_fill = true;
    v.selection.bg_fill = CORAL;
    v.selection.stroke = Stroke::new(1.0, INK);
    let w = &mut v.widgets;
    for (state, fill) in [
        (&mut w.noninteractive, c.card),
        (&mut w.inactive, c.control),
        (&mut w.hovered, c.hover),
        (&mut w.active, c.pressed),
        (&mut w.open, c.hover),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.0, c.text);
        state.corner_radius = CornerRadius::same(8);
        state.expansion = 0.0;
    }
    w.noninteractive.bg_stroke = Stroke::new(1.0, c.control);
}

pub fn bar(ui: &egui::Ui) -> Frame {
    Frame::new()
        .fill(Shades::of(ui).panel)
        .inner_margin(Margin::symmetric(16, 10))
}

pub fn side(ui: &egui::Ui) -> Frame {
    Frame::new()
        .fill(Shades::of(ui).panel)
        .inner_margin(Margin::same(14))
}

pub fn stage(ui: &egui::Ui) -> Frame {
    Frame::new().fill(Shades::of(ui).back).inner_margin(16)
}

pub fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(Shades::of(ui).card)
        .corner_radius(12)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), add);
        });
    ui.add_space(4.0);
}

pub fn title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).strong().size(15.5));
}

pub fn name(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.label(RichText::new(text).color(dim(ui)))
}

pub enum Mark {
    Live,
    Quiet,
    Alert,
}

pub fn pill(ui: &mut egui::Ui, text: &str, mark: Mark) -> egui::Response {
    let c = Shades::of(ui);
    let (fill, colour) = match mark {
        Mark::Live => (CORAL, INK),
        Mark::Quiet => (c.control, c.dim),
        Mark::Alert => (c.control, c.text),
    };
    Frame::new()
        .fill(fill)
        .corner_radius(20)
        .inner_margin(Margin::symmetric(10, 3))
        .show(ui, |ui| {
            if matches!(mark, Mark::Alert) {
                dot(ui);
            }
            ui.label(RichText::new(text).color(colour))
        })
        .response
}

fn dot(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 18.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, CORAL);
}

pub fn problem(ui: &mut egui::Ui, text: &str) {
    ui.horizontal_wrapped(|ui| {
        dot(ui);
        ui.label(text);
    });
}

pub fn main_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let text = RichText::new(text).color(INK);
    ui.add(egui::Button::new(text).fill(CORAL))
}

/// A row of equally wide options of which one is chosen.
pub fn choice<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, &str)],
    works: impl Fn(&T) -> bool,
) {
    let c = Shades::of(ui);
    Frame::new()
        .fill(c.back)
        .corner_radius(9)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.spacing_mut().button_padding.x = 2.0;
                let gaps = 3.0 * (options.len().max(1) - 1) as f32;
                let width = (ui.available_width() - gaps) / options.len().max(1) as f32;
                for (option, text) in options {
                    let chosen = value == option;
                    let colour = if chosen { INK } else { c.dim };
                    let fill = if chosen { CORAL } else { Color32::TRANSPARENT };
                    let button = egui::Button::new(RichText::new(*text).color(colour).size(13.5))
                        .fill(fill)
                        .corner_radius(7)
                        .min_size(egui::vec2(width, 28.0));
                    if ui.add_enabled(works(option), button).clicked() {
                        *value = option.clone();
                    }
                }
            });
        });
}

/// An on/off switch with its name on the left. Returns true when it was changed.
pub fn switch(ui: &mut egui::Ui, text: &str, on: &mut bool) -> bool {
    let size = egui::vec2(ui.available_width(), 28.0);
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, text)
    });
    let c = Shades::of(ui);
    let how = ui.ctx().animate_bool_responsive(response.id, *on);
    let painter = ui.painter();
    let left = rect.left_center();
    let font = egui::TextStyle::Body.resolve(ui.style());
    painter.text(left, egui::Align2::LEFT_CENTER, text, font, c.text);
    let track = egui::Rect::from_center_size(
        rect.right_center() - egui::vec2(20.0, 0.0),
        egui::vec2(38.0, 22.0),
    );
    painter.rect_filled(track, 11.0, c.hover.lerp_to_gamma(CORAL, how));
    if response.has_focus() {
        painter.rect_stroke(
            track,
            11.0,
            Stroke::new(2.0, c.text),
            egui::StrokeKind::Outside,
        );
    }
    let x = egui::lerp(track.left() + 11.0..=track.right() - 11.0, how);
    painter.circle_filled(egui::pos2(x, track.center().y), 8.0, PAPER);
    response.changed()
}

pub fn slider(
    ui: &mut egui::Ui,
    text: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
    show: impl Fn(f64) -> String,
) {
    slider_row(ui, text, value, range, show, false);
}

/// For values where doubling matters more than adding, such as ISO.
pub fn log_slider(
    ui: &mut egui::Ui,
    text: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
    show: impl Fn(f64) -> String,
) {
    slider_row(ui, text, value, range, show, true);
}

fn slider_row(
    ui: &mut egui::Ui,
    text: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
    show: impl Fn(f64) -> String,
    logarithmic: bool,
) {
    ui.horizontal(|ui| {
        name(ui, text);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(show(*value));
        });
    });
    ui.spacing_mut().slider_width = ui.available_width();
    let slider = Slider::new(value, range)
        .logarithmic(logarithmic)
        .show_value(false);
    ui.add(slider);
}
