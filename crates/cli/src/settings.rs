//! What the user can change, and what the phone reports back.

use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Sent whole to the phone on every change. It ignores the fields it does not know.
/// Keep in step with `CameraSettings` in `ios/Sources/PlugLens/Controls.swift`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub lens: String,
    pub zoom: f64,
    pub auto_focus: bool,
    pub focus: f64,
    pub auto_exposure: bool,
    pub exposure_bias: f64,
    pub iso: f64,
    pub shutter_us: f64,
    pub auto_white_balance: bool,
    pub temperature: f64,
    pub tint: f64,
    pub torch: f64,
    pub bitrate_mbps: f64,
    pub dim_screen: bool,
    /// "720p", "1080p" or "4k".
    pub resolution: String,
    pub fps: u32,
    pub stabilization: String,
    pub hdr: bool,
    /// Clockwise degrees: 0, 90, 180 or 270. Done on the PC.
    pub rotate: u16,
    /// Left-right flip. Done on the PC, after rotating.
    pub mirror: bool,
    /// Up-down flip. Done on the PC, after rotating.
    pub flip_vertical: bool,
    /// Colour, done on the PC. Brightness and hue go from -1 to 1, the others from 0 to 2.
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub hue: f64,
    /// Play the sound of a shared screen. Done on the PC.
    pub sound: bool,
    /// From 0 to 1.
    pub volume: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lens: "wide".into(),
            zoom: 1.0,
            auto_focus: true,
            focus: 0.5,
            auto_exposure: true,
            exposure_bias: 0.0,
            iso: 100.0,
            shutter_us: 16_667.0,
            auto_white_balance: true,
            temperature: 5000.0,
            tint: 0.0,
            torch: 0.0,
            bitrate_mbps: 20.0,
            dim_screen: false,
            resolution: "1080p".into(),
            fps: 30,
            stabilization: "off".into(),
            hdr: false,
            rotate: 0,
            mirror: false,
            flip_vertical: false,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            hue: 0.0,
            sound: true,
            volume: 1.0,
        }
    }
}

impl Settings {
    /// The matching value of GStreamer's `video-direction`.
    pub fn direction(&self) -> &'static str {
        // An up-down flip is a left-right flip turned by 180 degrees.
        let half_turn = if self.flip_vertical { 180 } else { 0 };
        match (
            (self.rotate + half_turn) % 360,
            self.mirror != self.flip_vertical,
        ) {
            (90, false) => "90r",
            (180, false) => "180",
            (270, false) => "90l",
            (90, true) => "ul-lr",
            (180, true) => "vert",
            (270, true) => "ur-ll",
            (_, true) => "horiz",
            _ => "identity",
        }
    }

    pub fn mode(&self) -> Mode {
        Mode {
            resolution: self.resolution.clone(),
            fps: self.fps,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mode {
    pub resolution: String,
    pub fps: u32,
}

impl Mode {
    pub fn size(&self) -> (u32, u32) {
        match self.resolution.as_str() {
            "4k" => (3840, 2160),
            "720p" => (1280, 720),
            _ => (1920, 1080),
        }
    }

    /// Mbit/s that look close to the source.
    pub fn good_bitrate(&self) -> f64 {
        let at_30 = match self.resolution.as_str() {
            "4k" => 60.0,
            "720p" => 10.0,
            _ => 20.0,
        };
        match (self.fps > 30, at_30) {
            (false, b) => b,
            (true, 60.0) => 100.0,
            (true, b) => b * 2.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lens {
    pub id: String,
    pub name: String,
}

/// Limits of the current lens and its live values. Mirrors `CameraInfo` in the iPhone app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub lenses: Vec<Lens>,
    /// Empty when the iPhone app is too old to change the mode.
    #[serde(default)]
    pub modes: Vec<Mode>,
    /// What it records now, which can differ from what was asked.
    #[serde(default)]
    pub mode: Option<Mode>,
    #[serde(default)]
    pub stabilizations: Vec<String>,
    #[serde(default)]
    pub can_hdr: bool,
    pub lens: String,
    pub max_zoom: f64,
    pub can_focus: bool,
    /// False on simple Android phones, which only have automatic exposure.
    #[serde(default = "yes")]
    pub can_expose: bool,
    pub can_set_white_balance: bool,
    pub has_torch: bool,
    pub min_iso: f64,
    pub max_iso: f64,
    pub min_shutter_us: f64,
    pub max_shutter_us: f64,
    pub min_bias: f64,
    pub max_bias: f64,
    pub focus: f64,
    pub iso: f64,
    pub shutter_us: f64,
    pub temperature: f64,
    pub tint: f64,
    pub heat: i64,
    /// What the phone sends now; less than the setting when the connection is slow.
    #[serde(default)]
    pub bitrate_mbps: f64,
}

fn yes() -> bool {
    true
}

/// The saved file: the last used settings and the named presets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub current: Settings,
    pub presets: BTreeMap<String, Settings>,
    /// Whether phones may connect over Wi-Fi.
    pub wifi: bool,
    /// Dark or light window; `None` follows the system.
    pub dark: Option<bool>,
}

impl Store {
    pub fn identity_path() -> Result<PathBuf> {
        Ok(Self::path()
            .ok_or("no home folder")?
            .with_file_name("identity.json"))
    }

    fn path() -> Option<PathBuf> {
        if cfg!(windows) {
            let base = PathBuf::from(std::env::var_os("APPDATA")?);
            return Some(base.join("PlugLens").join("settings.json"));
        }
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
        Some(base.join("pluglens/settings.json"))
    }

    pub fn load() -> Self {
        let mut store: Self = Self::path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|bytes| {
                serde_json::from_slice(&bytes)
                    .inspect_err(|e| eprintln!("ignoring damaged settings file: {e}"))
                    .ok()
            })
            .unwrap_or_default();
        // A light that turns on by itself would be a nasty surprise.
        store.current.torch = 0.0;
        store
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path().ok_or("no home folder")?;
        std::fs::create_dir_all(path.parent().expect("path has a folder"))?;
        // Rename, so a crash cannot leave half a file.
        let temporary = path.with_extension("tmp");
        std::fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(temporary, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_names_the_iphone_app_expects() {
        let json = serde_json::to_value(Settings::default()).unwrap();
        for key in [
            "lens",
            "zoom",
            "autoFocus",
            "focus",
            "autoExposure",
            "exposureBias",
            "iso",
            "shutterUs",
            "autoWhiteBalance",
            "temperature",
            "tint",
            "torch",
            "bitrateMbps",
            "dimScreen",
            "resolution",
            "fps",
            "stabilization",
            "hdr",
        ] {
            assert!(json.get(key).is_some(), "{key}");
        }
    }

    #[test]
    fn flips_combine_with_rotation() {
        let direction = |rotate, mirror, flip_vertical| {
            Settings {
                rotate,
                mirror,
                flip_vertical,
                ..Settings::default()
            }
            .direction()
        };
        assert_eq!(direction(0, false, true), "vert");
        assert_eq!(direction(0, true, true), "180");
        assert_eq!(direction(180, false, true), "horiz");
        // Clockwise, then upside down: the same as swapping across the other diagonal.
        assert_eq!(direction(90, false, true), "ur-ll");
        assert_eq!(direction(270, true, true), "90r");
    }

    #[test]
    fn old_files_with_missing_fields_still_load() {
        let store: Store = serde_json::from_str(r#"{"current":{"zoom":2.0}}"#).unwrap();
        assert_eq!(store.current.zoom, 2.0);
        assert!(store.current.auto_focus);
    }
}
