use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const VK_RBUTTON: u32 = 0x02;
pub const VK_MBUTTON: u32 = 0x04;
pub const VK_XBUTTON1: u32 = 0x05;
pub const VK_XBUTTON2: u32 = 0x06;
pub const VK_F6: u32 = 0x75;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Language {
    En,
    Pl,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Theme {
    Dark,
    Oled,
}

impl Theme {
    pub fn to_u8(self) -> u8 {
        match self {
            Theme::Dark => 0,
            Theme::Oled => 1,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Theme::Oled,
            _ => Theme::Dark,
        }
    }
}

impl Language {
    pub fn to_u8(self) -> u8 {
        match self {
            Language::En => 0,
            Language::Pl => 1,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Language::Pl,
            _ => Language::En,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Trigger {
    Key(u32),
    MouseRight,
    MouseMiddle,
    MouseX1,
    MouseX2,
}

impl Trigger {
    pub fn from_vk(vk: u32) -> Self {
        match vk {
            VK_RBUTTON => Trigger::MouseRight,
            VK_MBUTTON => Trigger::MouseMiddle,
            VK_XBUTTON1 => Trigger::MouseX1,
            VK_XBUTTON2 => Trigger::MouseX2,
            _ => Trigger::Key(vk),
        }
    }

    pub fn vk_code(self) -> u32 {
        match self {
            Trigger::Key(vk) => vk,
            Trigger::MouseRight => VK_RBUTTON,
            Trigger::MouseMiddle => VK_MBUTTON,
            Trigger::MouseX1 => VK_XBUTTON1,
            Trigger::MouseX2 => VK_XBUTTON2,
        }
    }

    pub fn is_mouse(self) -> bool {
        !matches!(self, Trigger::Key(_))
    }

    pub fn display(self, lang: Language) -> String {
        match (self, lang) {
            (Trigger::Key(vk), _) => format_vk(vk),
            (Trigger::MouseRight, Language::En) => "RMB".to_string(),
            (Trigger::MouseRight, Language::Pl) => "PPM".to_string(),
            (Trigger::MouseMiddle, Language::En) => "MMB".to_string(),
            (Trigger::MouseMiddle, Language::Pl) => "ŚPM".to_string(),
            (Trigger::MouseX1, _) => "Mouse 4".to_string(),
            (Trigger::MouseX2, _) => "Mouse 5".to_string(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub trigger: Trigger,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self {
            ctrl: false,
            alt: false,
            shift: false,
            trigger: Trigger::Key(VK_F6),
        }
    }
}

impl Hotkey {
    pub fn matches(&self, ctrl: bool, alt: bool, shift: bool) -> bool {
        if self.trigger.is_mouse() && !self.ctrl && !self.alt && !self.shift {
            return true;
        }
        self.ctrl == ctrl && self.alt == alt && self.shift == shift
    }

    pub fn display(&self, lang: Language) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        parts.push(self.trigger.display(lang));
        parts.join(" + ")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum TriggerMode {
    Toggle,
    Hold,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ClickButton {
    Left,
    Right,
    Middle,
}

impl ClickButton {
    pub fn label(self, lang: Language) -> &'static str {
        match (self, lang) {
            (ClickButton::Left, Language::En) => "LMB",
            (ClickButton::Right, Language::En) => "RMB",
            (ClickButton::Middle, Language::En) => "MMB",
            (ClickButton::Left, Language::Pl) => "LPM",
            (ClickButton::Right, Language::Pl) => "PPM",
            (ClickButton::Middle, Language::Pl) => "ŚPM",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ClickType {
    Single,
    Double,
}

impl ClickType {
    pub fn label(self, lang: Language) -> &'static str {
        match (self, lang) {
            (ClickType::Single, Language::En) => "Single",
            (ClickType::Double, Language::En) => "Double",
            (ClickType::Single, Language::Pl) => "Pojedynczy",
            (ClickType::Double, Language::Pl) => "Podwójny",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum AutoStopMode {
    None,
    Clicks,
    Seconds,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ClickPositionMode {
    Cursor,
    Fixed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum OverlayPosition {
    RightCenter,
    LeftCenter,
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
}

impl OverlayPosition {
    pub const ALL: [OverlayPosition; 6] = [
        OverlayPosition::RightCenter,
        OverlayPosition::LeftCenter,
        OverlayPosition::TopRight,
        OverlayPosition::TopLeft,
        OverlayPosition::BottomRight,
        OverlayPosition::BottomLeft,
    ];

    pub fn label(self, lang: Language) -> &'static str {
        match (self, lang) {
            (OverlayPosition::RightCenter, Language::En) => "Right center",
            (OverlayPosition::LeftCenter, Language::En) => "Left center",
            (OverlayPosition::TopRight, Language::En) => "Top right",
            (OverlayPosition::TopLeft, Language::En) => "Top left",
            (OverlayPosition::BottomRight, Language::En) => "Bottom right",
            (OverlayPosition::BottomLeft, Language::En) => "Bottom left",
            (OverlayPosition::RightCenter, Language::Pl) => "Prawy środek",
            (OverlayPosition::LeftCenter, Language::Pl) => "Lewy środek",
            (OverlayPosition::TopRight, Language::Pl) => "Prawy górny",
            (OverlayPosition::TopLeft, Language::Pl) => "Lewy górny",
            (OverlayPosition::BottomRight, Language::Pl) => "Prawy dolny",
            (OverlayPosition::BottomLeft, Language::Pl) => "Lewy dolny",
        }
    }

    pub fn to_u8(self) -> u8 {
        match self {
            OverlayPosition::RightCenter => 0,
            OverlayPosition::LeftCenter => 1,
            OverlayPosition::TopRight => 2,
            OverlayPosition::TopLeft => 3,
            OverlayPosition::BottomRight => 4,
            OverlayPosition::BottomLeft => 5,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => OverlayPosition::LeftCenter,
            2 => OverlayPosition::TopRight,
            3 => OverlayPosition::TopLeft,
            4 => OverlayPosition::BottomRight,
            5 => OverlayPosition::BottomLeft,
            _ => OverlayPosition::RightCenter,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub language: Language,
    pub theme: Theme,

    pub cps: u32,
    pub random_cps: bool,
    pub cps_min: u32,
    pub cps_max: u32,

    pub real_hold_duration: bool,
    pub hold_min_ms: u32,
    pub hold_max_ms: u32,

    pub hotkey: Hotkey,
    pub trigger_mode: TriggerMode,

    pub click_button: ClickButton,
    pub click_type: ClickType,

    pub auto_stop_mode: AutoStopMode,
    pub auto_stop_clicks: u32,
    pub auto_stop_seconds: u32,

    pub position_mode: ClickPositionMode,
    pub fixed_x: i32,
    pub fixed_y: i32,

    pub overlay_enabled: bool,
    pub overlay_position: OverlayPosition,
    pub overlay_opacity: f32,

    pub close_to_tray: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: Language::En,
            theme: Theme::Oled,

            cps: 10,
            random_cps: false,
            cps_min: 10,
            cps_max: 14,

            real_hold_duration: true,
            hold_min_ms: 15,
            hold_max_ms: 40,

            hotkey: Hotkey::default(),
            trigger_mode: TriggerMode::Toggle,

            click_button: ClickButton::Left,
            click_type: ClickType::Single,

            auto_stop_mode: AutoStopMode::None,
            auto_stop_clicks: 100,
            auto_stop_seconds: 60,

            position_mode: ClickPositionMode::Cursor,
            fixed_x: 960,
            fixed_y: 540,

            overlay_enabled: true,
            overlay_position: OverlayPosition::RightCenter,
            overlay_opacity: 1.0,

            close_to_tray: true,
        }
    }
}

impl AppConfig {
    pub fn sanitize(&mut self) {
        self.cps = self.cps.clamp(1, 50);
        self.cps_min = self.cps_min.clamp(1, 50);
        self.cps_max = self.cps_max.clamp(1, 50);
        if self.cps_min > self.cps_max {
            self.cps_max = self.cps_min;
        }
        self.hold_min_ms = self.hold_min_ms.clamp(1, 150);
        self.hold_max_ms = self.hold_max_ms.clamp(1, 150);
        if self.hold_min_ms > self.hold_max_ms {
            self.hold_max_ms = self.hold_min_ms;
        }
        self.auto_stop_clicks = self.auto_stop_clicks.clamp(1, 1_000_000);
        self.auto_stop_seconds = self.auto_stop_seconds.clamp(1, 86_400);
        self.overlay_opacity = self.overlay_opacity.clamp(0.25, 1.0);
    }

    pub fn load() -> Self {
        let path = config_path();
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&text) {
                cfg.sanitize();
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = config_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(&path, json);
        }
    }
}

fn config_path() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata)
            .join("Autoclicker")
            .join("config.json");
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("config.json");
        }
    }
    PathBuf::from("config.json")
}

pub fn format_vk(vk: u32) -> String {
    match vk {
        0x08 => "Backspace".to_string(),
        0x09 => "Tab".to_string(),
        0x0D => "Enter".to_string(),
        0x13 => "Pause".to_string(),
        0x14 => "CapsLock".to_string(),
        0x1B => "Esc".to_string(),
        0x20 => "Space".to_string(),
        0x21 => "PageUp".to_string(),
        0x22 => "PageDown".to_string(),
        0x23 => "End".to_string(),
        0x24 => "Home".to_string(),
        0x25 => "Left".to_string(),
        0x26 => "Up".to_string(),
        0x27 => "Right".to_string(),
        0x28 => "Down".to_string(),
        0x2C => "PrintScreen".to_string(),
        0x2D => "Insert".to_string(),
        0x2E => "Delete".to_string(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x60..=0x69 => format!("Num {}", vk - 0x60),
        0x6A => "Num *".to_string(),
        0x6B => "Num +".to_string(),
        0x6D => "Num -".to_string(),
        0x6E => "Num .".to_string(),
        0x6F => "Num /".to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x90 => "NumLock".to_string(),
        0x91 => "ScrollLock".to_string(),
        0xBA => ";".to_string(),
        0xBB => "=".to_string(),
        0xBC => ",".to_string(),
        0xBD => "-".to_string(),
        0xBE => ".".to_string(),
        0xBF => "/".to_string(),
        0xC0 => "~".to_string(),
        0xDB => "[".to_string(),
        0xDC | 0xE2 => "\\".to_string(),
        0xDD => "]".to_string(),
        0xDE => "'".to_string(),
        _ => format!("Key 0x{:02X}", vk),
    }
}
