use crate::config::{Language, Theme};
use std::ffi::c_void;
use std::mem::size_of;
use tiny_skia::Color;

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: u32 = 19;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_CAPTION_COLOR: u32 = 35;

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: *mut c_void,
        dw_attribute: u32,
        pv_attribute: *const c_void,
        cb_attribute: u32,
    ) -> i32;
}

pub const RGB_TEXT: (u8, u8, u8) = (232, 236, 242);
pub const RGB_MUTED: (u8, u8, u8) = (142, 149, 162);
pub const RGB_ACCENT: (u8, u8, u8) = (46, 204, 113);
pub const RGB_WARN: (u8, u8, u8) = (245, 198, 92);

pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub card: Color,
    pub border: Color,
    pub surface: Color,
    pub hover: Color,
    pub selected: Color,
    pub sel_border: Color,
    pub accent: Color,
    pub warn: Color,
    pub pill_active_bg: Color,
    pub pill_active_bd: Color,
    pub pill_paused_bg: Color,
    pub pill_paused_bd: Color,
    pub check_bg: Color,
    pub check_border: Color,
    pub track: Color,
    pub num_disabled_bg: Color,
    pub num_disabled_bd: Color,
    pub num_bg: Color,
    pub num_hover_bg: Color,
    pub num_focus_bg: Color,
    pub num_border: Color,
    pub dd_disabled_bg: Color,
    pub popup_bg: Color,
}

pub fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Oled => Palette {
            bg: rgba(0, 0, 0, 255),
            card: rgba(0, 0, 0, 255),
            border: rgba(36, 38, 44, 255),
            surface: rgba(0, 0, 0, 255),
            hover: rgba(20, 22, 28, 255),
            selected: rgba(28, 32, 42, 255),
            sel_border: rgba(76, 86, 108, 255),
            accent: rgba(46, 204, 113, 255),
            warn: rgba(245, 198, 92, 255),
            pill_active_bg: rgba(0, 0, 0, 255),
            pill_active_bd: rgba(46, 204, 113, 150),
            pill_paused_bg: rgba(0, 0, 0, 255),
            pill_paused_bd: rgba(245, 198, 92, 150),
            check_bg: rgba(10, 28, 18, 255),
            check_border: rgba(44, 48, 56, 255),
            track: rgba(28, 30, 36, 255),
            num_disabled_bg: rgba(0, 0, 0, 255),
            num_disabled_bd: rgba(26, 28, 34, 255),
            num_bg: rgba(0, 0, 0, 255),
            num_hover_bg: rgba(18, 20, 26, 255),
            num_focus_bg: rgba(22, 25, 32, 255),
            num_border: rgba(40, 43, 52, 255),
            dd_disabled_bg: rgba(0, 0, 0, 255),
            popup_bg: rgba(0, 0, 0, 255),
        },
        Theme::Dark => Palette {
            bg: rgba(17, 18, 22, 255),
            card: rgba(24, 26, 31, 255),
            border: rgba(40, 43, 52, 255),
            surface: rgba(32, 35, 42, 255),
            hover: rgba(42, 46, 55, 255),
            selected: rgba(46, 52, 66, 255),
            sel_border: rgba(82, 92, 114, 255),
            accent: rgba(46, 204, 113, 255),
            warn: rgba(245, 198, 92, 255),
            pill_active_bg: rgba(22, 38, 30, 255),
            pill_active_bd: rgba(46, 204, 113, 110),
            pill_paused_bg: rgba(42, 34, 18, 255),
            pill_paused_bd: rgba(245, 198, 92, 120),
            check_bg: rgba(46, 204, 113, 45),
            check_border: rgba(50, 54, 65, 255),
            track: rgba(38, 41, 50, 255),
            num_disabled_bg: rgba(22, 24, 29, 255),
            num_disabled_bd: rgba(34, 37, 45, 255),
            num_bg: rgba(29, 32, 39, 255),
            num_hover_bg: rgba(38, 42, 50, 255),
            num_focus_bg: rgba(38, 43, 54, 255),
            num_border: rgba(44, 48, 58, 255),
            dd_disabled_bg: rgba(26, 28, 34, 255),
            popup_bg: rgba(28, 30, 37, 255),
        },
    }
}

pub unsafe fn apply_window_theme(hwnd: *mut c_void, theme: Theme) {
    let dark: i32 = 1;
    if DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &dark as *const i32 as *const c_void,
        size_of::<i32>() as u32,
    ) != 0
    {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE_OLD,
            &dark as *const i32 as *const c_void,
            size_of::<i32>() as u32,
        );
    }
    let caption_color: u32 = match theme {
        Theme::Oled => 0x0000_0000,
        Theme::Dark => 0x0016_1211,
    };
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_CAPTION_COLOR,
        &caption_color as *const u32 as *const c_void,
        size_of::<u32>() as u32,
    );
    let border_color: u32 = match theme {
        Theme::Oled => 0x002C_2624,
        Theme::Dark => 0x0034_2B28,
    };
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR,
        &border_color as *const u32 as *const c_void,
        size_of::<u32>() as u32,
    );
}

pub struct Strings {
    pub status_active: &'static str,
    pub status_paused: &'static str,
    pub status_off: &'static str,
    pub to_tray: &'static str,
    pub tab_clicker: &'static str,
    pub tab_options: &'static str,
    pub sec_speed: &'static str,
    pub random_range: &'static str,
    pub speed_label: &'static str,
    pub real_hold: &'static str,
    pub sec_activation: &'static str,
    pub hotkey_label: &'static str,
    pub exit_label: &'static str,
    pub disabled: &'static str,
    pub press_key: &'static str,
    pub mode_label: &'static str,
    pub hotkey_conflict: &'static str,
    pub sec_click: &'static str,
    pub button_label: &'static str,
    pub key_label: &'static str,
    pub type_label: &'static str,
    pub sec_position: &'static str,
    pub pos_cursor: &'static str,
    pub pos_fixed: &'static str,
    pub pick_point: &'static str,
    pub pick_prompt: &'static str,
    pub window_lock: &'static str,
    pub select_window: &'static str,
    pub no_open_windows: &'static str,
    pub sec_autostop: &'static str,
    pub stop_none: &'static str,
    pub stop_clicks: &'static str,
    pub stop_time: &'static str,
    pub click_limit: &'static str,
    pub stop_after: &'static str,
    pub sec_overlay_tray: &'static str,
    pub show_overlay: &'static str,
    pub opacity: &'static str,
    pub sound_feedback: &'static str,
    pub close_to_tray: &'static str,
    pub sec_appearance: &'static str,
    pub theme_label: &'static str,
    pub lang_label: &'static str,
    pub footer_toggle: &'static str,
    pub footer_hold: &'static str,
    pub footer_exit: &'static str,
    pub sec_target: &'static str,
    pub target_reset: &'static str,
    pub target_clicks: &'static str,
    pub target_hint: &'static str,
}

pub fn tr(lang: Language) -> Strings {
    match lang {
        Language::En => Strings {
            status_active: "ACTIVATED",
            status_paused: "PAUSED",
            status_off: "OFF",
            to_tray: "To tray",
            tab_clicker: "Clicker",
            tab_options: "Options",
            sec_speed: "SPEED",
            random_range: "Random range",
            speed_label: "Rate",
            real_hold: "Real click hold",
            sec_activation: "ACTIVATION",
            hotkey_label: "Hotkey",
            exit_label: "Exit",
            disabled: "Disabled",
            press_key: "Press key... (Esc)",
            mode_label: "Mode",
            hotkey_conflict: "Hotkey already in use",
            sec_click: "CLICK",
            button_label: "Button",
            key_label: "Key",
            type_label: "Type",
            sec_position: "CLICK POSITION",
            pos_cursor: "Cursor",
            pos_fixed: "Fixed point",
            pick_point: "Pick point",
            pick_prompt: "Click... (Esc)",
            window_lock: "Window lock",
            select_window: "Select app...",
            no_open_windows: "No open apps found",
            sec_autostop: "AUTO-STOP",
            stop_none: "None",
            stop_clicks: "Clicks",
            stop_time: "Time",
            click_limit: "Click limit",
            stop_after: "Stop after",
            sec_overlay_tray: "OVERLAY & TRAY",
            show_overlay: "Show overlay",
            opacity: "Opacity",
            sound_feedback: "Toggle sound",
            close_to_tray: "Close (X) minimizes to tray",
            sec_appearance: "APPEARANCE",
            theme_label: "Theme",
            lang_label: "Language",
            footer_toggle: "Start / Stop",
            footer_hold: "Hold to click",
            footer_exit: "Exit",
            sec_target: "TEST TARGET",
            target_reset: "Reset",
            target_clicks: "TOTAL CLICKS",
            target_hint: "Click target to test CPS",
        },
        Language::Pl => Strings {
            status_active: "AKTYWOWANY",
            status_paused: "WSTRZYMANY",
            status_off: "WYŁĄCZONY",
            to_tray: "Do tray'a",
            tab_clicker: "Kliker",
            tab_options: "Opcje",
            sec_speed: "PRĘDKOŚĆ",
            random_range: "Losowy zakres",
            speed_label: "Tempo",
            real_hold: "Realny czas kliku",
            sec_activation: "AKTYWACJA",
            hotkey_label: "Skrót",
            exit_label: "Wyjście",
            disabled: "Wyłączony",
            press_key: "Naciśnij klawisz... (Esc)",
            mode_label: "Tryb",
            hotkey_conflict: "Ten skrót jest już używany",
            sec_click: "KLIKNIĘCIE",
            button_label: "Przycisk",
            key_label: "Klawisz",
            type_label: "Typ",
            sec_position: "POZYCJA KLIKNIĘCIA",
            pos_cursor: "Kursor",
            pos_fixed: "Stały punkt",
            pick_point: "Wskaż punkt",
            pick_prompt: "Kliknij... (Esc)",
            window_lock: "Blokada na okno",
            select_window: "Wybierz aplikację...",
            no_open_windows: "Brak otwartych aplikacji",
            sec_autostop: "AUTO-STOP",
            stop_none: "Brak",
            stop_clicks: "Kliknięcia",
            stop_time: "Czas",
            click_limit: "Limit kliknięć",
            stop_after: "Zatrzymaj po",
            sec_overlay_tray: "OVERLAY I ZASOBNIK",
            show_overlay: "Pokaż overlay",
            opacity: "Przezroczystość",
            sound_feedback: "Dźwięk przełączenia",
            close_to_tray: "Zamykanie (X) chowa do tray'a",
            sec_appearance: "WYGLĄD",
            theme_label: "Motyw",
            lang_label: "Język",
            footer_toggle: "Start / Stop",
            footer_hold: "Przytrzymaj",
            footer_exit: "Zamknij",
            sec_target: "TARCZA TESTOWA",
            target_reset: "Reset",
            target_clicks: "KLIKNIĘĆ",
            target_hint: "Klikaj w tarczę, aby sprawdzić CPS",
        },
    }
}
