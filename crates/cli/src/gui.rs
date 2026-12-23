//! The window: live preview on the left, camera controls on the right.

use crate::settings::{Info, Mode, Settings, Store};
use crate::webcam::{self, Link, PREVIEW_SIZE, Shared};
use crate::wifi::{self, Wifi};
use crate::{Result, explain};
use eframe::egui::{self, Color32, RichText, Slider};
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
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("pluglens")
            .with_inner_size([1180.0, 720.0])
            .with_min_inner_size([760.0, 460.0]),
        ..Default::default()
    };
    eframe::run_native(
        "PlugLens",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            let ctx = cc.egui_ctx.clone();
            let _ = shared
                .on_change
                .set(Box::new(move || ctx.request_repaint()));
            shared.lock().status = "Looking for the iPhone…".into();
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
                store,
                preset_name: String::new(),
                picture: None,
                unsaved_since: None,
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
    store: Store,
    preset_name: String,
    picture: Option<egui::TextureHandle>,
    unsaved_since: Option<Instant>,
    problem: Option<String>,
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let (info, status, streaming, fps, mbit, preview) = {
            let mut s = self.shared.lock();
            (
                s.info.clone(),
                s.status.clone(),
                s.streaming,
                s.fps,
                s.mbit,
                s.preview.take(),
            )
        };
        if let Some(map) = preview.as_ref().and_then(|b| b.map_readable().ok()) {
            let image = egui::ColorImage::from_rgba_unmultiplied(PREVIEW_SIZE, &map);
            match &mut self.picture {
                Some(t) => t.set(image, egui::TextureOptions::LINEAR),
                None => {
                    let options = egui::TextureOptions::LINEAR;
                    self.picture = Some(ui.ctx().load_texture("preview", image, options));
                }
            }
        }
        if !streaming {
            self.picture = None;
        }

        let before = self.store.clone();
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                if self.wifi.is_some() && ui.button("Connect by Wi-Fi").clicked() {
                    self.store.wifi = true;
                    self.show_code(ui.ctx());
                }
                status_bar(ui, streaming, &status, fps, mbit, info.as_ref());
            });
            if let Some(problem) = &self.problem {
                ui.colored_label(Color32::LIGHT_RED, problem);
            }
        });
        egui::Panel::right("controls")
            .default_size(340.0)
            .min_size(300.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().slider_width = 170.0;
                        let s = &mut self.store.current;
                        match &info {
                            Some(info) => camera_controls(ui, s, info),
                            None => {
                                ui.add_space(8.0);
                                ui.weak("Camera controls appear when the iPhone is connected.");
                            }
                        }
                        picture_controls(ui, s);
                        self.presets(ui);
                    });
            });
        egui::CentralPanel::default().show(ui, |ui| {
            let area = ui.available_size();
            ui.centered_and_justified(|ui| match &self.picture {
                Some(t) => {
                    ui.add(egui::Image::new(t).fit_to_exact_size(area));
                }
                None => {
                    ui.label(RichText::new(&status).size(18.0));
                }
            });
        });

        self.wifi_window(ui.ctx(), streaming);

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
                ui.label("1. Connect the iPhone and this PC to the same network.");
                ui.label("2. Open PlugLens on the iPhone and tap Scan QR code.");
                ui.label("3. Point it at this code:");
                ui.vertical_centered(|ui| {
                    ui.add(egui::Image::new(&code).fit_to_exact_size(egui::vec2(300.0, 300.0)));
                });
                if streaming {
                    ui.colored_label(Color32::LIGHT_GREEN, "Connected");
                }
                if let Some(problem) = wifi.problem() {
                    ui.colored_label(Color32::LIGHT_RED, problem);
                }
                ui.weak("Do not share this code: it lets a phone connect to this PC.");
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
                ui.checkbox(&mut self.store.wifi, "Allow Wi-Fi connections");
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

    fn presets(&mut self, ui: &mut egui::Ui) {
        section(ui, "Presets");
        let mut remove = None;
        for (name, preset) in &self.store.presets {
            ui.horizontal(|ui| {
                if ui.button(name).on_hover_text("Use this preset").clicked() {
                    self.store.current = preset.clone();
                }
                if ui.small_button("Delete").clicked() {
                    remove = Some(name.clone());
                }
            });
        }
        if let Some(name) = remove {
            self.store.presets.remove(&name);
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.preset_name)
                    .hint_text("New preset name")
                    .desired_width(170.0),
            );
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
        ui.add_space(8.0);
        if ui.button("Reset everything to automatic").clicked() {
            self.store.current = Settings::default();
        }
        ui.add_space(8.0);
    }
}

/// Its rules need root to read, so this only tells whether there may be a block.
fn firewall_is_on() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        std::fs::read_to_string("/etc/ufw/ufw.conf")
            .is_ok_and(|text| text.lines().any(|line| line.trim() == "ENABLED=yes"))
    });
    *ON
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(title).strong().size(15.0));
    ui.add_space(2.0);
}

fn status_bar(
    ui: &mut egui::Ui,
    streaming: bool,
    status: &str,
    fps: f64,
    mbit: f64,
    info: Option<&Info>,
) {
    if !streaming {
        ui.colored_label(Color32::ORANGE, "Not connected");
        ui.label(status);
        return;
    }
    ui.colored_label(Color32::LIGHT_GREEN, "Live");
    ui.label(status);
    ui.separator();
    ui.label(format!("{fps:.0} fps   {mbit:.1} Mbit/s"));
    let slow = |i: &Info| {
        let mode = i.mode.as_ref()?;
        (i.bitrate_mbps > 0.0 && i.bitrate_mbps < mode.good_bitrate() * 0.3).then_some(())
    };
    if info.and_then(slow).is_some() {
        ui.colored_label(
            Color32::YELLOW,
            "Slow connection: choose a lower resolution or 30 fps",
        );
    }
    match info.map_or(0, |i| i.heat) {
        0 => {}
        1 => _ = ui.colored_label(Color32::YELLOW, "iPhone is warm"),
        _ => _ = ui.colored_label(Color32::LIGHT_RED, "iPhone is hot: let it cool down"),
    }
}

fn shutter_text(us: f64) -> String {
    format!("1/{:.0} s", 1e6 / us.max(1.0))
}

fn camera_controls(ui: &mut egui::Ui, s: &mut Settings, info: &Info) {
    section(ui, "Camera");
    let front = s.lens == "front";
    let other = if front { "back" } else { "front" };
    if ui.button(format!("Switch to {other} camera")).clicked() {
        s.lens = if front { "wide" } else { "front" }.into();
        s.zoom = 1.0;
    }
    ui.horizontal_wrapped(|ui| {
        for lens in &info.lenses {
            if ui.selectable_label(s.lens == lens.id, &lens.name).clicked() && s.lens != lens.id {
                s.lens = lens.id.clone();
                s.zoom = 1.0;
            }
        }
    });
    ui.add(
        Slider::new(&mut s.zoom, 1.0..=info.max_zoom.max(1.0))
            .logarithmic(true)
            .fixed_decimals(1)
            .suffix("x")
            .text("Zoom"),
    );

    video_controls(ui, s, info);

    section(ui, "Focus");
    if info.can_focus {
        if ui.checkbox(&mut s.auto_focus, "Automatic").changed() && !s.auto_focus {
            s.focus = info.focus;
        }
        ui.add_enabled(
            !s.auto_focus,
            Slider::new(&mut s.focus, 0.0..=1.0)
                .fixed_decimals(2)
                .text("Near to far"),
        );
    } else {
        ui.weak("This lens has fixed focus.");
    }

    section(ui, "Exposure");
    if ui.checkbox(&mut s.auto_exposure, "Automatic").changed() && !s.auto_exposure {
        s.iso = info.iso;
        s.shutter_us = info.shutter_us;
    }
    if s.auto_exposure {
        ui.add(
            Slider::new(&mut s.exposure_bias, info.min_bias..=info.max_bias)
                .fixed_decimals(1)
                .text("Brightness"),
        );
        ui.weak(format!(
            "Now: ISO {:.0}, {}",
            info.iso,
            shutter_text(info.shutter_us)
        ));
    } else {
        ui.add(
            Slider::new(&mut s.iso, info.min_iso..=info.max_iso)
                .logarithmic(true)
                .fixed_decimals(0)
                .text("ISO"),
        );
        ui.add(
            Slider::new(&mut s.shutter_us, info.min_shutter_us..=info.max_shutter_us)
                .logarithmic(true)
                .custom_formatter(|us, _| shutter_text(us))
                .custom_parser(|text| {
                    let n: f64 = text
                        .trim()
                        .trim_start_matches("1/")
                        .trim_end_matches('s')
                        .trim()
                        .parse()
                        .ok()?;
                    (n > 0.0).then(|| 1e6 / n)
                })
                .text("Shutter"),
        );
    }

    if info.can_set_white_balance {
        section(ui, "White balance");
        if ui
            .checkbox(&mut s.auto_white_balance, "Automatic")
            .changed()
            && !s.auto_white_balance
        {
            s.temperature = info.temperature.clamp(2500.0, 9000.0);
            s.tint = info.tint.clamp(-100.0, 100.0);
        }
        ui.add_enabled_ui(!s.auto_white_balance, |ui| {
            ui.add(
                Slider::new(&mut s.temperature, 2500.0..=9000.0)
                    .step_by(50.0)
                    .suffix(" K")
                    .text("Warmth"),
            );
            ui.add(
                Slider::new(&mut s.tint, -100.0..=100.0)
                    .fixed_decimals(0)
                    .text("Tint"),
            );
        });
    }

    section(ui, "iPhone");
    if info.has_torch {
        ui.add(
            Slider::new(&mut s.torch, 0.0..=1.0)
                .custom_formatter(|v, _| match v {
                    v if v <= 0.0 => "Off".into(),
                    v => format!("{:.0}%", v * 100.0),
                })
                .text("Flashlight"),
        );
    }
    ui.checkbox(&mut s.dim_screen, "Black phone screen (saves battery)");
}

fn video_controls(ui: &mut egui::Ui, s: &mut Settings, info: &Info) {
    section(ui, "Video");
    if info.modes.is_empty() {
        ui.weak("Update the iPhone app to change these.");
    }
    let before = s.mode();
    ui.horizontal(|ui| {
        ui.label("Resolution");
        for (id, name) in [("720p", "720p"), ("1080p", "1080p"), ("4k", "4K")] {
            let works = info.modes.iter().any(|m| m.resolution == id);
            ui.add_enabled_ui(works, |ui| {
                ui.selectable_value(&mut s.resolution, id.into(), name)
            });
        }
    });
    ui.horizontal(|ui| {
        ui.label("Frame rate");
        for fps in [24, 30, 60] {
            let mode = Mode {
                resolution: s.resolution.clone(),
                fps,
            };
            ui.add_enabled_ui(info.modes.contains(&mode), |ui| {
                ui.selectable_value(&mut s.fps, fps, format!("{fps}"))
            });
        }
    });
    if s.mode() != before {
        s.bitrate_mbps = s.mode().good_bitrate();
    }
    ui.add(
        Slider::new(&mut s.bitrate_mbps, 5.0..=120.0)
            .step_by(1.0)
            .suffix(" Mbit/s")
            .text("Quality"),
    );
    if info.stabilizations.len() > 1 {
        ui.horizontal(|ui| {
            ui.label("Stabilization");
            for (id, name) in [
                ("off", "Off"),
                ("standard", "Standard"),
                ("cinematic", "Cinematic"),
            ] {
                if info.stabilizations.iter().any(|s| s == id) {
                    let choice = ui.selectable_value(&mut s.stabilization, id.into(), name);
                    if id == "cinematic" {
                        choice.on_hover_text("Smoothest, but adds delay");
                    }
                }
            }
        });
    }
    if info.can_hdr {
        ui.checkbox(&mut s.hdr, "HDR (more detail in bright and dark areas)");
    }
}

fn picture_controls(ui: &mut egui::Ui, s: &mut Settings) {
    section(ui, "Picture");
    ui.horizontal(|ui| {
        ui.label("Rotate");
        for degrees in [0, 90, 180, 270] {
            ui.selectable_value(&mut s.rotate, degrees, format!("{degrees}°"));
        }
    });
    ui.horizontal(|ui| {
        ui.label("Flip");
        ui.checkbox(&mut s.mirror, "Left-right");
        ui.checkbox(&mut s.flip_vertical, "Up-down");
    });
    section(ui, "Colour");
    for (value, range, name) in [
        (&mut s.brightness, -0.5..=0.5, "Brightness"),
        (&mut s.contrast, 0.5..=1.5, "Contrast"),
        (&mut s.saturation, 0.0..=2.0, "Saturation"),
        (&mut s.hue, -1.0..=1.0, "Hue"),
    ] {
        ui.add(Slider::new(value, range).fixed_decimals(2).text(name));
    }
    if ui.button("Reset colour").clicked() {
        let normal = Settings::default();
        s.brightness = normal.brightness;
        s.contrast = normal.contrast;
        s.saturation = normal.saturation;
        s.hue = normal.hue;
    }
}
