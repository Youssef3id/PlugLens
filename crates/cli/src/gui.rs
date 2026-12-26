//! The window: live preview with quick controls, and all settings on the right.

use crate::settings::{Info, Mode, Settings, Store};
use crate::style::{self, Mark};
use crate::webcam::{self, Link, Shared};
use crate::wifi::{self, Wifi};
use crate::{Result, explain};
use eframe::egui::{self, RichText, Slider};
use pluglens_usb::apple::{self, Missing};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SAVE_DELAY: Duration = Duration::from_secs(1);

pub fn run(
    connect: impl Fn() -> Result<Link> + Send + 'static,
    wifi: Option<Arc<Wifi>>,
    show_code: bool,
    no_webcam: bool,
) -> Result<()> {
    let store = Store::load();
    let shared = Shared::new(store.current.clone());
    if let Some(wifi) = &wifi {
        wifi.enable(store.wifi);
    }
    shared.lock().no_webcam = no_webcam;
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/pluglens-256.png"))
            .expect("our own icon is a good picture");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("pluglens")
            .with_icon(icon)
            .with_inner_size([1180.0, 720.0])
            .with_min_inner_size([760.0, 460.0]),
        ..Default::default()
    };
    eframe::run_native(
        "PlugLens",
        options,
        Box::new(move |cc| {
            style::apply(&cc.egui_ctx);
            style::set_dark(&cc.egui_ctx, store.dark);
            let ctx = cc.egui_ctx.clone();
            let _ = shared
                .on_change
                .set(Box::new(move || ctx.request_repaint()));
            shared.lock().status = "Looking for the phone…".into();
            let worker = shared.clone();
            let thread = std::thread::spawn(move || {
                if let Err(e) = webcam::run(connect, &worker) {
                    let mut state = worker.lock();
                    state.streaming = false;
                    state.status = format!("Stopped: {}", explain(&*e));
                    drop(state);
                    if let Some(notify) = worker.on_change.get() {
                        notify();
                    }
                }
            });
            let mut window = Window {
                shared,
                worker: Some(thread),
                wifi,
                code: None,
                show_controls: true,
                tab: Tab::Camera,
                store,
                preset_name: String::new(),
                picture: None,
                unsaved_since: None,
                mirror: false,
                mirror_ratio: 0.0,
                problem: None,
            };
            if show_code {
                window.store.wifi = true;
                window.show_code(&cc.egui_ctx);
                if let Some(wifi) = &window.wifi {
                    wifi.enable(true);
                }
            }
            Ok(Box::new(window))
        }),
    )
    .map_err(|e| e.to_string().into())
}

struct Window {
    shared: Arc<Shared>,
    worker: Option<std::thread::JoinHandle<()>>,
    /// None when testing over TCP.
    wifi: Option<Arc<Wifi>>,
    /// The QR code, while its window is open.
    code: Option<egui::TextureHandle>,
    show_controls: bool,
    tab: Tab,
    store: Store,
    preset_name: String,
    picture: Option<egui::TextureHandle>,
    unsaved_since: Option<Instant>,
    /// The window with only the picture is open.
    mirror: bool,
    /// Width divided by height of the picture when that window got its size.
    mirror_ratio: f32,
    problem: Option<String>,
}

/// OBS shows this name in its list of windows.
const MIRROR_TITLE: &str = "PlugLens Mirror";
const MIRROR_HINT: &str = "Only the phone's picture, without buttons. In OBS, choose the window \
     \"PlugLens Mirror\". Do not minimize the main window meanwhile.";
/// For Windows, where PlugLens has no webcam of its own yet.
const WEBCAM_HINT: &str = "1. Open the mirror window.\n\
     2. In OBS, add a Window Capture of \"PlugLens Mirror\" and set its capture method to \
     \"Windows 10 (1903 and up)\".\n\
     3. Click Start Virtual Camera in OBS, and choose \"OBS Virtual Camera\" in your video app.\n\
     Do not minimize either PlugLens window meanwhile.";

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let (
            info,
            status,
            missing,
            streaming,
            screen,
            sound,
            sound_only,
            pixels,
            fps,
            mbit,
            preview,
        ) = {
            let mut s = self.shared.lock();
            (
                s.info.clone(),
                s.status.clone(),
                s.missing,
                s.streaming,
                s.screen,
                s.sound,
                s.sound_only,
                s.size,
                s.fps,
                s.mbit,
                s.preview.take(),
            )
        };
        if let Some((map, size)) = preview
            .as_ref()
            .and_then(|(b, size)| Some((b.map_readable().ok()?, *size)))
        {
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &map);
            match &mut self.picture {
                Some(t) => t.set(image, egui::TextureOptions::LINEAR),
                None => {
                    let options = egui::TextureOptions::LINEAR;
                    self.picture = Some(ui.ctx().load_texture("preview", image, options));
                }
            }
        }
        if !streaming || sound_only {
            self.picture = None;
        }

        let before = self.store.clone();
        let live = Live {
            on: streaming,
            screen,
            sound,
            sound_only,
            pixels,
            status,
            missing,
            fps,
            mbit,
            info,
        };
        egui::Panel::top("header")
            .frame(style::bar(ui))
            .show(ui, |ui| self.header(ui, &live));
        if self.show_controls {
            egui::Panel::right("controls")
                .frame(style::side(ui))
                .resizable(false)
                .exact_size(340.0)
                .show(ui, |ui| self.controls(ui, &live));
        }
        egui::CentralPanel::default()
            .frame(style::stage(ui))
            .show(ui, |ui| self.stage(ui, &live));

        self.wifi_window(ui.ctx(), streaming);
        self.mirror_window(ui.ctx());

        if self.store != before {
            if let Some(wifi) = &self.wifi {
                wifi.enable(self.store.wifi);
            }
            self.shared.lock().settings = self.store.current.clone();
            self.unsaved_since = Some(Instant::now());
        }
        if let Some(since) = self.unsaved_since {
            if since.elapsed() >= SAVE_DELAY {
                self.save();
            } else {
                ui.ctx().request_repaint_after(SAVE_DELAY);
            }
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.unsaved_since.is_some() {
            self.save();
        }
        self.shared.lock().quit = true;
        let asked = Instant::now();
        while self.worker.as_ref().is_some_and(|w| !w.is_finished())
            && asked.elapsed() < Duration::from_secs(2)
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        // SAFETY: nothing is left to clean up. A normal exit can hang in NVIDIA's exit
        // handlers if the stream did not stop in time.
        unsafe { libc::_exit(0) }
    }
}

impl Window {
    fn save(&mut self) {
        self.unsaved_since = None;
        self.problem = self
            .store
            .save()
            .err()
            .map(|e| format!("Could not save the settings: {e}"));
    }

    fn show_code(&mut self, ctx: &egui::Context) {
        let Some(wifi) = &self.wifi else { return };
        let code = wifi
            .code()
            .and_then(|text| qrcode::QrCode::new(text).map_err(|e| e.to_string().into()));
        match code {
            Ok(code) => {
                // Scanners need an empty border of 4 modules.
                let (inner, border) = (code.width(), 4);
                let size = inner + 2 * border;
                let mut pixels = vec![255u8; size * size];
                for (i, colour) in code.to_colors().into_iter().enumerate() {
                    if colour == qrcode::Color::Dark {
                        let (x, y) = (i % inner + border, i / inner + border);
                        pixels[y * size + x] = 0;
                    }
                }
                let image = egui::ColorImage::from_gray([size, size], &pixels);
                let options = egui::TextureOptions::NEAREST;
                self.code = Some(ctx.load_texture("code", image, options));
                self.problem = None;
            }
            Err(e) => self.problem = Some(format!("Could not make the QR code: {e}")),
        }
    }

    fn wifi_window(&mut self, ctx: &egui::Context, streaming: bool) {
        let (Some(wifi), Some(code)) = (self.wifi.clone(), self.code.clone()) else {
            return;
        };
        let mut open = true;
        let mut renew = false;
        egui::Window::new("Connect by Wi-Fi")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(340.0);
                style::switch(ui, "Allow Wi-Fi connections", &mut self.store.wifi);
                if !self.store.wifi {
                    ui.weak("Wi-Fi is off. Only a phone on the cable can connect.");
                    return;
                }
                ui.separator();
                ui.label("1. Connect the phone and this PC to the same network.");
                ui.label("2. Open PlugLens on the phone and tap Scan the QR code.");
                ui.label("3. Point it at this code:");
                ui.vertical_centered(|ui| {
                    ui.add(egui::Image::new(&code).fit_to_exact_size(egui::vec2(300.0, 300.0)));
                });
                if streaming {
                    style::pill(ui, "Connected", Mark::Live);
                }
                if let Some(problem) = wifi.problem() {
                    style::problem(ui, &problem);
                }
                ui.weak("Do not share this code: it lets a phone connect to this PC.");
                if cfg!(windows) {
                    ui.weak("If Windows asks about the firewall, allow PlugLens on this network.");
                }
                if firewall_is_on() {
                    ui.separator();
                    ui.label("Not connecting? Allow it in the firewall once:");
                    let command = format!("sudo ufw allow {}/tcp comment PlugLens", wifi::PORT);
                    ui.horizontal_wrapped(|ui| {
                        ui.code(&command);
                        if ui.button("Copy").clicked() {
                            ui.ctx().copy_text(command.clone());
                        }
                    });
                }
                ui.separator();
                renew = ui
                    .button("Make a new code")
                    .on_hover_text("Phones that scanned the old code must scan again")
                    .clicked();
            });
        if !open {
            self.code = None;
        } else if renew {
            match wifi.renew() {
                Ok(()) => self.show_code(ctx),
                Err(e) => self.problem = Some(format!("Could not make a new code: {e}")),
            }
        }
    }

    fn toggle_mirror(&mut self) {
        self.mirror = !self.mirror;
        self.mirror_ratio = 0.0;
    }

    /// Only the picture, so that OBS and other recorders can take it without our buttons.
    fn mirror_window(&mut self, ctx: &egui::Context) {
        if !self.mirror {
            return;
        }
        let id = egui::ViewportId::from_hash_of("mirror");
        let ratio = self.picture.as_ref().map(|p| p.aspect_ratio());
        // As large as the picture, but it must fit on this display.
        let fit = |ratio: f32| {
            let picture = self.picture.as_ref().map_or(egui::Vec2::ZERO, |p| {
                p.resolution_vec2() / ctx.pixels_per_point()
            });
            let room = ctx.input(|i| i.viewport().monitor_size);
            let room = room.unwrap_or(egui::vec2(1600.0, 900.0)) * 0.9;
            let height = picture.y.min(room.y).min(room.x / ratio);
            egui::vec2(height * ratio, height)
        };
        let mut builder = egui::ViewportBuilder::default()
            .with_app_id("pluglens")
            .with_title(MIRROR_TITLE);
        if self.mirror_ratio == 0.0 {
            builder = builder.with_inner_size(ratio.map_or(egui::vec2(400.0, 800.0), fit));
        }
        // The phone was turned, or another one was connected.
        let turned = ratio.filter(|r| (r - self.mirror_ratio).abs() > 0.01);
        if let Some(ratio) = turned {
            if self.mirror_ratio != 0.0 {
                ctx.send_viewport_cmd_to(id, egui::ViewportCommand::InnerSize(fit(ratio)));
            }
            self.mirror_ratio = ratio;
        }
        let mut open = true;
        ctx.show_viewport_immediate(id, builder, |ui, _| {
            let all = ui.max_rect();
            ui.painter().rect_filled(all, 0.0, egui::Color32::BLACK);
            if let Some(picture) = &self.picture {
                let ratio = picture.aspect_ratio();
                let width = all.width().min(all.height() * ratio);
                let size = egui::vec2(width, width / ratio);
                let place = egui::Rect::from_center_size(all.center(), size);
                ui.put(place, egui::Image::new(picture).fit_to_exact_size(size));
            }
            open =
                !ui.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape));
        });
        if !open {
            self.mirror = false;
        }
    }

    fn header(&mut self, ui: &mut egui::Ui, live: &Live) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("PlugLens").size(18.0).strong());
            ui.add_space(8.0);
            let (text, mark) = match live.on {
                true if live.sound_only => ("Phone sound", Mark::Live),
                true if live.screen => ("Phone screen", Mark::Live),
                true => ("Live", Mark::Live),
                false => ("Waiting for the phone", Mark::Quiet),
            };
            style::pill(ui, text, mark);
            if live.on && !live.sound_only {
                let size = live.info.as_ref().and_then(|i| i.mode.as_ref());
                let screen = live.pixels.filter(|_| live.screen);
                let screen = screen.map_or(String::new(), |(w, h)| format!("{w} x {h}   "));
                let size = size.map_or(screen, |m| match m.resolution.as_str() {
                    "4k" => "4K   ".into(),
                    other => format!("{other}   "),
                });
                ui.label(
                    RichText::new(format!(
                        "{size}{:.0} fps   {:.0} Mbit/s",
                        live.fps, live.mbit
                    ))
                    .color(style::dim(ui)),
                );
                warnings(ui, live.info.as_ref());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let text = if self.show_controls {
                    "Hide controls"
                } else {
                    "Show controls"
                };
                if ui.button(text).clicked() {
                    self.show_controls = !self.show_controls;
                }
                let dark = ui.visuals().dark_mode;
                let text = if dark { "Light mode" } else { "Dark mode" };
                if ui.button(text).clicked() {
                    self.store.dark = Some(!dark);
                    style::set_dark(ui.ctx(), self.store.dark);
                }
                let text = if self.mirror {
                    "Close mirror window"
                } else {
                    "Mirror window"
                };
                // Sound alone has nothing to show there.
                if (self.mirror || !live.sound_only)
                    && ui.button(text).on_hover_text(MIRROR_HINT).clicked()
                {
                    self.toggle_mirror();
                }
                if self.wifi.is_some() && ui.button("Wi-Fi").clicked() {
                    // Only a look: the user may have turned Wi-Fi off on purpose.
                    self.show_code(ui.ctx());
                }
            });
        });
        if let Some(problem) = &self.problem {
            style::problem(ui, problem);
        }
    }

    /// For someone who asks to connect by Wi-Fi, so it also turns Wi-Fi on.
    fn open_wifi(&mut self, ctx: &egui::Context) {
        self.store.wifi = true;
        self.show_code(ctx);
    }

    /// The picture, or what to do to get one.
    fn stage(&mut self, ui: &mut egui::Ui, live: &Live) {
        if live.sound_only {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() / 2.0 - 40.0).max(0.0));
                ui.label(RichText::new("Sound from your phone").size(26.0).strong());
                ui.add_space(6.0);
                let text = match (self.store.current.sound, live.sound) {
                    (false, _) => "The sound is turned off on this computer.",
                    (true, false) => "Play something on the phone.",
                    (true, true) => "Playing here, without the phone's screen.",
                };
                ui.label(RichText::new(text).color(style::dim(ui)));
            });
            return;
        }
        let Some(picture) = self.picture.clone() else {
            return self.welcome(ui, live);
        };
        let bar = if live.info.is_some() { 56.0 } else { 0.0 };
        let area = ui.available_rect_before_wrap();
        let space = egui::vec2(area.width(), (area.height() - bar).max(1.0));
        let ratio = picture.aspect_ratio();
        let width = space.x.min(space.y * ratio);
        let size = egui::vec2(width, width / ratio);
        let top = area.min + egui::vec2((space.x - size.x) / 2.0, (space.y - size.y) / 2.0);
        let image = egui::Image::new(&picture).corner_radius(12);
        ui.put(
            egui::Rect::from_min_size(top, size),
            image.fit_to_exact_size(size),
        );
        if let Some(info) = &live.info {
            let place =
                egui::Rect::from_min_max(egui::pos2(area.min.x, area.max.y - bar + 14.0), area.max);
            ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
                quick_bar(ui, &mut self.store.current, info)
            });
        }
    }

    fn welcome(&mut self, ui: &mut egui::Ui, live: &Live) {
        ui.vertical_centered(|ui| {
            let half = if live.missing.is_some() { 280.0 } else { 170.0 };
            ui.add_space((ui.available_height() / 2.0 - half).max(0.0));
            ui.label(RichText::new("Connect your phone").size(26.0).strong());
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "On the phone, open PlugLens and tap Webcam or Share screen or sound. Connect with:",
                )
                .color(style::dim(ui)),
            );
            ui.add_space(18.0);
            ui.allocate_ui(egui::vec2(400.0, 0.0), |ui| {
                if let Some(missing) = live.missing {
                    driver_card(ui, missing);
                }
                style::card(ui, |ui| {
                    ui.label(RichText::new("USB cable").strong());
                    ui.label(
                        RichText::new(
                            "Best quality, up to 4K 60. Plug it in and unlock the phone. An Android phone also needs USB debugging.",
                        )
                        .color(style::dim(ui)),
                    );
                });
                if self.wifi.is_some() {
                    style::card(ui, |ui| {
                        ui.label(RichText::new("Wi-Fi").strong());
                        ui.label(
                            RichText::new("No cable. Scan a code once and it connects by itself.")
                                .color(style::dim(ui)),
                        );
                        ui.add_space(8.0);
                        if style::main_button(ui, "Show QR code").clicked() {
                            self.open_wifi(ui.ctx());
                        }
                    });
                }
            });
            ui.add_space(12.0);
            ui.label(RichText::new(&live.status).small().color(style::dim(ui)));
        });
    }

    fn controls(&mut self, ui: &mut egui::Ui, live: &Live) {
        if live.screen {
            screen_controls(ui, &mut self.store.current, live);
            if !live.sound_only {
                self.obs_card(ui, "Record in OBS", MIRROR_HINT);
            }
            return;
        }
        let info = live.info.as_ref();
        let tabs = [
            (Tab::Camera, "Camera"),
            (Tab::Picture, "Picture"),
            (Tab::Presets, "Presets"),
        ];
        style::choice(ui, &mut self.tab, &tabs, |_| true);
        ui.add_space(10.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Room for the scroll bar.
                ui.set_max_width(ui.available_width() - 8.0);
                if !webcam::HAS_WEBCAM && self.tab == Tab::Camera && live.on {
                    self.obs_card(ui, "Use as a webcam", WEBCAM_HINT);
                }
                let s = &mut self.store.current;
                match (self.tab, info) {
                    (Tab::Camera, Some(info)) => camera_tab(ui, s, info),
                    (Tab::Camera, None) => {
                        ui.label(
                            RichText::new("These controls appear when the phone is connected.")
                                .color(style::dim(ui)),
                        );
                    }
                    (Tab::Picture, _) => picture_tab(ui, s),
                    (Tab::Presets, _) => self.presets_tab(ui),
                }
            });
    }

    fn obs_card(&mut self, ui: &mut egui::Ui, title: &str, hint: &str) {
        style::card(ui, |ui| {
            style::title(ui, title);
            ui.label(RichText::new(hint).color(style::dim(ui)));
            ui.add_space(8.0);
            let text = if self.mirror {
                "Close mirror window"
            } else {
                "Open mirror window"
            };
            if style::main_button(ui, text).clicked() {
                self.toggle_mirror();
            }
        });
    }

    fn presets_tab(&mut self, ui: &mut egui::Ui) {
        let mut remove = None;
        style::card(ui, |ui| {
            style::title(ui, "Save these settings");
            ui.horizontal(|ui| {
                let field = egui::TextEdit::singleline(&mut self.preset_name)
                    .hint_text("For example: Meeting")
                    .desired_width(ui.available_width() - 70.0);
                ui.add(field);
                let name = self.preset_name.trim().to_owned();
                if ui
                    .add_enabled(!name.is_empty(), egui::Button::new("Save"))
                    .clicked()
                {
                    let mut preset = self.store.current.clone();
                    preset.torch = 0.0;
                    self.store.presets.insert(name, preset);
                    self.preset_name.clear();
                }
            });
        });
        if !self.store.presets.is_empty() {
            style::card(ui, |ui| {
                style::title(ui, "Your presets");
                for (name, preset) in &self.store.presets {
                    ui.horizontal(|ui| {
                        ui.label(name);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Delete").clicked() {
                                remove = Some(name.clone());
                            }
                            if ui.button("Use").clicked() {
                                self.store.current = preset.clone();
                            }
                        });
                    });
                }
            });
        }
        if let Some(name) = remove {
            self.store.presets.remove(&name);
        }
        if ui.button("Reset everything to automatic").clicked() {
            self.store.current = Settings::default();
        }
    }
}

/// What the stream is doing now.
struct Live {
    on: bool,
    screen: bool,
    sound: bool,
    /// There is no picture.
    sound_only: bool,
    /// Size of a shared screen.
    pixels: Option<(i32, i32)>,
    status: String,
    missing: Option<Missing>,
    fps: f64,
    mbit: f64,
    info: Option<Info>,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Camera,
    Picture,
    Presets,
}

/// What to do about an iPhone that is plugged in but does not connect.
fn driver_card(ui: &mut egui::Ui, missing: Missing) {
    let (title, text, button) = match missing {
        Missing::Driver => (
            "Your iPhone needs Apple's driver",
            "The iPhone is plugged in, but Windows cannot talk to it yet. The driver comes with \
             iTunes from Apple:\n\
             1. Download iTunes and install it. You do not have to open it.\n\
             2. Unplug the iPhone and plug it in again.\n\
             3. Unlock it and tap Trust.",
            "Download the driver from Apple",
        ),
        Missing::Service => (
            "Apple's driver is not running",
            "The driver is installed, but it does not answer. Restart the PC. If that does not \
             help, install iTunes from Apple again.",
            "Download iTunes from Apple",
        ),
        Missing::Trust => (
            "Unlock your iPhone and tap Trust",
            "The iPhone is plugged in, but does not let this PC in yet. No question on the phone? \
             Unplug it and plug it in again. If that does not help, install the driver again.",
            "Download the driver from Apple",
        ),
    };
    style::card(ui, |ui| {
        ui.label(RichText::new(title).strong());
        ui.label(RichText::new(text).color(style::dim(ui)));
        ui.add_space(8.0);
        let clicked = if missing == Missing::Driver {
            style::main_button(ui, button).clicked()
        } else {
            ui.button(button).clicked()
        };
        if clicked {
            ui.ctx().open_url(egui::OpenUrl::new_tab(apple::DRIVER_URL));
        }
    });
}

/// Its rules need root to read, so this only tells whether there may be a block.
fn firewall_is_on() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        std::fs::read_to_string("/etc/ufw/ufw.conf")
            .is_ok_and(|text| text.lines().any(|line| line.trim() == "ENABLED=yes"))
    });
    *ON
}

fn warnings(ui: &mut egui::Ui, info: Option<&Info>) {
    let Some(info) = info else { return };
    let slow = info.mode.as_ref().is_some_and(|mode| {
        info.bitrate_mbps > 0.0 && info.bitrate_mbps < mode.good_bitrate() * 0.3
    });
    if slow {
        style::pill(ui, "Slow connection", Mark::Alert)
            .on_hover_text("Choose a lower resolution or 30 fps, or use the cable");
    }
    match info.heat {
        0 => {}
        1 => _ = style::pill(ui, "Phone is warm", Mark::Alert),
        _ => _ = style::pill(ui, "Phone is hot", Mark::Alert).on_hover_text("Let it cool down"),
    }
}

/// Instead of the camera's controls, which do nothing for a shared screen.
fn screen_controls(ui: &mut egui::Ui, s: &mut Settings, live: &Live) {
    style::card(ui, |ui| {
        style::title(
            ui,
            if live.sound_only {
                "Phone sound"
            } else {
                "Phone screen"
            },
        );
        style::switch(ui, "Play the phone's sound", &mut s.sound);
        if s.sound {
            ui.horizontal(|ui| {
                ui.label("Volume");
                ui.add(Slider::new(&mut s.volume, 0.0..=1.0).show_value(false));
            });
        }
        let text = match (s.sound, live.sound) {
            (true, false) => "No sound yet. Play something on the phone.",
            _ => {
                "Heard on the phone too? In PlugLens on the phone, turn on \"Hear it only on the computer\"."
            }
        };
        ui.label(RichText::new(text).color(style::dim(ui)));
        ui.add_space(8.0);
        ui.label(
            RichText::new(
                "Choose screen, sound and quality in PlugLens on the phone. You can stop \
                 there too. Protected films may show a black picture.",
            )
            .color(style::dim(ui)),
        );
    });
}

fn choose_lens(s: &mut Settings, id: &str) {
    if s.lens != id {
        s.lens = id.into();
        s.zoom = 1.0;
    }
}

/// The controls people reach for during a call.
fn quick_bar(ui: &mut egui::Ui, s: &mut Settings, info: &Info) {
    ui.horizontal(|ui| {
        let front = s.lens == "front";
        if ui
            .button(if front { "Back camera" } else { "Front camera" })
            .clicked()
        {
            choose_lens(s, if front { "wide" } else { "front" });
        }
        if ui.selectable_label(s.mirror, "Mirror").clicked() {
            s.mirror = !s.mirror;
        }
        if ui.button("Rotate").clicked() {
            s.rotate = (s.rotate + 90) % 360;
        }
        if info.has_torch && ui.selectable_label(s.torch > 0.0, "Light").clicked() {
            s.torch = if s.torch > 0.0 { 0.0 } else { 1.0 };
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("{:.1}x", s.zoom)).color(style::dim(ui)));
            ui.spacing_mut().slider_width = 140.0;
            let zoom = Slider::new(&mut s.zoom, 1.0..=info.max_zoom.max(1.0));
            ui.add(zoom.logarithmic(true).show_value(false));
            ui.label("Zoom");
        });
    });
}

fn shutter_text(us: f64) -> String {
    format!("1/{:.0} s", 1e6 / us.max(1.0))
}

fn camera_tab(ui: &mut egui::Ui, s: &mut Settings, info: &Info) {
    style::card(ui, |ui| {
        style::title(ui, "Lens");
        let lenses: Vec<_> = info
            .lenses
            .iter()
            .map(|l| (l.id.clone(), l.name.as_str()))
            .collect();
        let mut lens = s.lens.clone();
        style::choice(ui, &mut lens, &lenses, |_| true);
        choose_lens(s, &lens);
    });

    style::card(ui, |ui| {
        style::title(ui, "Video");
        let before = s.mode();
        if info.modes.is_empty() {
            ui.label(RichText::new("Update the phone app to change these.").color(style::dim(ui)));
        }
        style::name(ui, "Resolution");
        let sizes =
            ["720p", "1080p", "4k"].map(|r| (r.to_owned(), if r == "4k" { "4K" } else { r }));
        style::choice(ui, &mut s.resolution, &sizes, |r| {
            info.modes.iter().any(|m| m.resolution == *r)
        });
        style::name(ui, "Frames per second");
        let resolution = s.resolution.clone();
        style::choice(
            ui,
            &mut s.fps,
            &[(24, "24"), (30, "30"), (60, "60")],
            |fps| {
                info.modes.contains(&Mode {
                    resolution: resolution.clone(),
                    fps: *fps,
                })
            },
        );
        if s.mode() != before {
            s.bitrate_mbps = s.mode().good_bitrate();
        }
        style::slider(ui, "Quality", &mut s.bitrate_mbps, 5.0..=120.0, |v| {
            format!("{v:.0} Mbit/s")
        });
        if info.stabilizations.len() > 1 {
            style::name(ui, "Stabilization")
                .on_hover_text("Cinematic is the smoothest, but adds delay");
            let all = [
                ("off", "Off"),
                ("standard", "Standard"),
                ("cinematic", "Cinematic"),
            ];
            let all = all.map(|(id, name)| (id.to_owned(), name));
            style::choice(ui, &mut s.stabilization, &all, |id| {
                info.stabilizations.contains(id)
            });
        }
        if info.can_hdr {
            style::switch(ui, "HDR", &mut s.hdr);
        }
    });

    style::card(ui, |ui| {
        style::title(ui, "Exposure");
        if !info.can_expose {
            s.auto_exposure = true;
        } else if style::switch(ui, "Automatic", &mut s.auto_exposure) && !s.auto_exposure {
            s.iso = info.iso;
            s.shutter_us = info.shutter_us;
        }
        if s.auto_exposure {
            style::slider(
                ui,
                "Brightness",
                &mut s.exposure_bias,
                info.min_bias..=info.max_bias,
                |v| format!("{v:+.1}"),
            );
        } else {
            style::log_slider(ui, "ISO", &mut s.iso, info.min_iso..=info.max_iso, |v| {
                format!("{v:.0}")
            });
            let range = info.min_shutter_us..=info.max_shutter_us;
            style::log_slider(ui, "Shutter", &mut s.shutter_us, range, shutter_text);
        }
    });

    style::card(ui, |ui| {
        style::title(ui, "Focus");
        if !info.can_focus {
            ui.label(RichText::new("This lens has fixed focus.").color(style::dim(ui)));
            return;
        }
        if style::switch(ui, "Automatic", &mut s.auto_focus) && !s.auto_focus {
            s.focus = info.focus;
        }
        if !s.auto_focus {
            style::slider(ui, "Near to far", &mut s.focus, 0.0..=1.0, |v| {
                format!("{:.0}%", v * 100.0)
            });
        }
    });

    if info.can_set_white_balance {
        style::card(ui, |ui| {
            style::title(ui, "White balance");
            if style::switch(ui, "Automatic", &mut s.auto_white_balance) && !s.auto_white_balance {
                s.temperature = info.temperature.clamp(2500.0, 9000.0);
                s.tint = info.tint.clamp(-100.0, 100.0);
            }
            if !s.auto_white_balance {
                style::slider(ui, "Warmth", &mut s.temperature, 2500.0..=9000.0, |v| {
                    format!("{v:.0} K")
                });
                style::slider(ui, "Tint", &mut s.tint, -100.0..=100.0, |v| {
                    format!("{v:+.0}")
                });
            }
        });
    }

    style::card(ui, |ui| {
        style::title(ui, "Phone");
        if info.has_torch {
            style::slider(ui, "Flashlight", &mut s.torch, 0.0..=1.0, |v| match v {
                v if v <= 0.0 => "Off".into(),
                v => format!("{:.0}%", v * 100.0),
            });
        }
        style::switch(ui, "Black screen to save battery", &mut s.dim_screen);
    });
}

fn picture_tab(ui: &mut egui::Ui, s: &mut Settings) {
    style::card(ui, |ui| {
        style::title(ui, "Position");
        style::name(ui, "Rotate");
        style::choice(
            ui,
            &mut s.rotate,
            &[(0, "0°"), (90, "90°"), (180, "180°"), (270, "270°")],
            |_| true,
        );
        style::switch(ui, "Mirror left and right", &mut s.mirror);
        style::switch(ui, "Flip upside down", &mut s.flip_vertical);
    });
    style::card(ui, |ui| {
        style::title(ui, "Colour");
        let percent = |v: f64| format!("{:.0}%", v * 100.0);
        style::slider(ui, "Brightness", &mut s.brightness, -0.5..=0.5, |v| {
            format!("{:+.0}%", v * 100.0)
        });
        style::slider(ui, "Contrast", &mut s.contrast, 0.5..=1.5, percent);
        style::slider(ui, "Saturation", &mut s.saturation, 0.0..=2.0, percent);
        style::slider(ui, "Hue", &mut s.hue, -1.0..=1.0, |v| {
            format!("{:+.0}°", v * 180.0)
        });
        ui.add_space(6.0);
        if ui.button("Reset colour").clicked() {
            let normal = Settings::default();
            s.brightness = normal.brightness;
            s.contrast = normal.contrast;
            s.saturation = normal.saturation;
            s.hue = normal.hue;
        }
    });
}
