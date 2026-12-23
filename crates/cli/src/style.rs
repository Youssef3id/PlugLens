//! Colours and small building blocks, so that every part of the window looks the same.

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Slider, Stroke};
use std::ops::RangeInclusive;

pub const BACK: Color32 = Color32::from_rgb(11, 13, 18);
const PANEL: Color32 = Color32::from_rgb(18, 21, 28);
const CARD: Color32 = Color32::from_rgb(26, 30, 39);
const CONTROL: Color32 = Color32::from_rgb(41, 47, 60);
const HOVER: Color32 = Color32::from_rgb(54, 62, 79);
const TEXT: Color32 = Color32::from_rgb(230, 233, 240);
pub const DIM: Color32 = Color32::from_rgb(150, 158, 175);
const ACCENT: Color32 = Color32::from_rgb(47, 111, 235);
pub const GOOD: Color32 = Color32::from_rgb(74, 210, 125);
pub const WARN: Color32 = Color32::from_rgb(245, 180, 70);
pub const BAD: Color32 = Color32::from_rgb(250, 110, 110);

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        use egui::{FontFamily::Proportional, FontId, TextStyle};
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(14.5, Proportional));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::new(14.5, Proportional));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::new(12.5, Proportional));
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.slider_rail_height = 5.0;

        let v = &mut style.visuals;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_corner_radius = CornerRadius::same(14);
        v.window_stroke = Stroke::new(1.0, CONTROL);
        v.extreme_bg_color = BACK;
        v.slider_trailing_fill = true;
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        let w = &mut v.widgets;
        for (state, fill) in [
            (&mut w.noninteractive, CARD),
            (&mut w.inactive, CONTROL),
            (&mut w.hovered, HOVER),
            (&mut w.active, ACCENT),
            (&mut w.open, HOVER),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke = Stroke::new(1.0, TEXT);
            state.corner_radius = CornerRadius::same(8);
            state.expansion = 0.0;
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0, CONTROL);
    });
}

pub fn bar() -> Frame {
    Frame::new()
        .fill(PANEL)
        .inner_margin(Margin::symmetric(16, 10))
}

pub fn side() -> Frame {
    Frame::new().fill(PANEL).inner_margin(Margin::same(14))
}

pub fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(CARD)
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
    ui.label(RichText::new(text).color(DIM))
}

pub fn pill(ui: &mut egui::Ui, text: &str, colour: Color32) -> egui::Response {
    Frame::new()
        .fill(colour.gamma_multiply(0.18))
        .corner_radius(20)
        .inner_margin(Margin::symmetric(10, 3))
        .show(ui, |ui| ui.label(RichText::new(text).color(colour)))
        .response
}

pub fn main_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let text = RichText::new(text).color(Color32::WHITE);
    ui.add(egui::Button::new(text).fill(ACCENT))
}

/// A row of equally wide options of which one is chosen.
pub fn choice<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, &str)],
    works: impl Fn(&T) -> bool,
) {
    Frame::new()
        .fill(BACK)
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
                    let colour = if chosen { Color32::WHITE } else { DIM };
                    let fill = if chosen { ACCENT } else { Color32::TRANSPARENT };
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
    let how = ui.ctx().animate_bool_responsive(response.id, *on);
    let painter = ui.painter();
    let left = rect.left_center();
    let font = egui::TextStyle::Body.resolve(ui.style());
    painter.text(left, egui::Align2::LEFT_CENTER, text, font, TEXT);
    let track = egui::Rect::from_center_size(
        rect.right_center() - egui::vec2(20.0, 0.0),
        egui::vec2(38.0, 22.0),
    );
    painter.rect_filled(track, 11.0, CONTROL.lerp_to_gamma(ACCENT, how));
    if response.has_focus() {
        painter.rect_stroke(
            track,
            11.0,
            Stroke::new(2.0, TEXT),
            egui::StrokeKind::Outside,
        );
    }
    let x = egui::lerp(track.left() + 11.0..=track.right() - 11.0, how);
    painter.circle_filled(egui::pos2(x, track.center().y), 8.0, Color32::WHITE);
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
