use crate::config::{
    AppConfig, AutoStopMode, ClickButton, ClickPositionMode, ClickType, Language, OverlayPosition,
    Theme, TriggerMode,
};
use crate::gfx::{Canvas, Fonts, Rect};
use crate::overlay::OverlayHandle;
use crate::tray::{self, TrayHandle};
use crate::{current_modifiers, RecordingHint, SharedState};
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tiny_skia::Color;

const WINDOW_W: f32 = 392.0;

const WS_OVERLAPPED: u32 = 0x0000_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WINDOW_STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;

const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;

const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;

const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETCURSOR: u32 = 0x0020;
const WM_SETICON: u32 = 0x0080;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_APP_REPAINT: u32 = 0x8020;

const TME_LEAVE: u32 = 0x0000_0002;
const HTCLIENT: isize = 1;
const ICON_SMALL: usize = 0;
const ICON_BIG: usize = 1;
const IMAGE_ICON: u32 = 1;
const LR_DEFAULTCOLOR: u32 = 0x0000;
const IDC_ARROW: *const u16 = 32512 as *const u16;
const IDC_HAND: *const u16 = 32649 as *const u16;
const IDC_SIZEWE: *const u16 = 32644 as *const u16;

const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;
const SRCCOPY: u32 = 0x00CC_0020;

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: u32 = 19;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_CAPTION_COLOR: u32 = 35;

const VK_BACK: usize = 0x08;
const VK_RETURN: usize = 0x0D;
const VK_ESCAPE: usize = 0x1B;

type WndProc =
    unsafe extern "system" fn(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;

#[repr(C)]
#[derive(Clone, Copy)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct MSG {
    hwnd: *mut c_void,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt: POINT,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: *mut c_void,
    f_erase: i32,
    rc_paint: RECT,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[repr(C)]
struct WNDCLASSEXW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: WndProc,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: *mut c_void,
    h_icon: *mut c_void,
    h_cursor: *mut c_void,
    hbr_background: *mut c_void,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: *mut c_void,
}

#[repr(C)]
struct TRACKMOUSEEVENT {
    cb_size: u32,
    dw_flags: u32,
    hwnd_track: *mut c_void,
    dw_hover_time: u32,
}

#[repr(C)]
struct BITMAPINFOHEADER {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct BITMAPINFO {
    bmi_header: BITMAPINFOHEADER,
    bmi_colors: [u32; 1],
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
    fn GetCurrentProcess() -> *mut c_void;
    fn SetProcessWorkingSetSize(
        h_process: *mut c_void,
        dw_minimum_working_set_size: usize,
        dw_maximum_working_set_size: usize,
    ) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: *mut c_void,
        dw_attribute: u32,
        pv_attribute: *const c_void,
        cb_attribute: u32,
    ) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
    fn CreateWindowExW(
        dw_ex_style: u32,
        lp_class_name: *const u16,
        lp_window_name: *const u16,
        dw_style: u32,
        x: i32,
        y: i32,
        n_width: i32,
        n_height: i32,
        h_wnd_parent: *mut c_void,
        h_menu: *mut c_void,
        h_instance: *mut c_void,
        lp_param: *mut c_void,
    ) -> *mut c_void;
    fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn GetMessageW(
        lp_msg: *mut MSG,
        h_wnd: *mut c_void,
        w_msg_filter_min: u32,
        w_msg_filter_max: u32,
    ) -> i32;
    fn TranslateMessage(lp_msg: *const MSG) -> i32;
    fn DispatchMessageW(lp_msg: *const MSG) -> isize;
    fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn SendMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn PostQuitMessage(n_exit_code: i32);
    fn ShowWindow(hwnd: *mut c_void, n_cmd_show: i32) -> i32;
    fn InvalidateRect(hwnd: *mut c_void, lp_rect: *const RECT, b_erase: i32) -> i32;
    fn BeginPaint(hwnd: *mut c_void, lp_paint: *mut PAINTSTRUCT) -> *mut c_void;
    fn EndPaint(hwnd: *mut c_void, lp_paint: *const PAINTSTRUCT) -> i32;
    fn SetWindowPos(
        hwnd: *mut c_void,
        hwnd_insert_after: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        u_flags: u32,
    ) -> i32;
    fn AdjustWindowRectExForDpi(
        lp_rect: *mut RECT,
        dw_style: u32,
        b_menu: i32,
        dw_ex_style: u32,
        dpi: u32,
    ) -> i32;
    fn GetDpiForWindow(hwnd: *mut c_void) -> u32;
    fn GetDpiForSystem() -> u32;
    fn GetSystemMetrics(n_index: i32) -> i32;
    fn LoadCursorW(h_instance: *mut c_void, lp_cursor_name: *const u16) -> *mut c_void;
    fn SetCursor(h_cursor: *mut c_void) -> *mut c_void;
    fn LoadImageW(
        h_inst: *mut c_void,
        name: *const u16,
        image_type: u32,
        cx: i32,
        cy: i32,
        fu_load: u32,
    ) -> *mut c_void;
    fn SetCapture(hwnd: *mut c_void) -> *mut c_void;
    fn ReleaseCapture() -> i32;
    fn TrackMouseEvent(lp_event_track: *mut TRACKMOUSEEVENT) -> i32;
    fn ScreenToClient(hwnd: *mut c_void, lp_point: *mut POINT) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn StretchDIBits(
        hdc: *mut c_void,
        x_dest: i32,
        y_dest: i32,
        dest_width: i32,
        dest_height: i32,
        x_src: i32,
        y_src: i32,
        src_width: i32,
        src_height: i32,
        lp_bits: *const c_void,
        lpbmi: *const BITMAPINFO,
        i_usage: u32,
        rop: u32,
    ) -> i32;
}

#[derive(Clone)]
pub struct UiHandle {
    hwnd: Arc<AtomicUsize>,
}

impl UiHandle {
    pub fn new() -> Self {
        Self {
            hwnd: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn set_hwnd(&self, hwnd: *mut c_void) {
        self.hwnd.store(hwnd as usize, Ordering::Release);
    }

    pub fn request_repaint(&self) {
        let hwnd = self.hwnd.load(Ordering::Acquire) as *mut c_void;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_REPAINT, 0, 0);
            }
        }
    }
}

pub fn trim_working_set() {
    unsafe {
        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Main,
    Options,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlId {
    ThemeBtn,
    FlagBtn,
    TrayBtn,
    TabClicker,
    TabOptions,
    CheckRandomCps,
    SliderCps,
    SliderCpsMin,
    SliderCpsMax,
    NumCps,
    NumCpsMin,
    NumCpsMax,
    CheckRealHold,
    NumHoldMin,
    NumHoldMax,
    BtnHotkey,
    ModeToggle,
    ModeHold,
    BtnLeft,
    BtnRight,
    BtnMiddle,
    TypeSingle,
    TypeDouble,
    PosCursor,
    PosFixed,
    NumFixedX,
    NumFixedY,
    BtnPickPoint,
    StopNone,
    StopClicks,
    StopSeconds,
    NumStopClicks,
    NumStopSeconds,
    CheckOverlay,
    DropdownOverlayPos,
    DropdownItem(u8),
    SliderOpacity,
    NumOpacity,
    CheckCloseToTray,
}

impl ControlId {
    fn is_slider(self) -> bool {
        matches!(
            self,
            ControlId::SliderCps
                | ControlId::SliderCpsMin
                | ControlId::SliderCpsMax
                | ControlId::SliderOpacity
        )
    }

    fn is_numeric(self) -> bool {
        matches!(
            self,
            ControlId::NumCps
                | ControlId::NumCpsMin
                | ControlId::NumCpsMax
                | ControlId::NumHoldMin
                | ControlId::NumHoldMax
                | ControlId::NumFixedX
                | ControlId::NumFixedY
                | ControlId::NumStopClicks
                | ControlId::NumStopSeconds
                | ControlId::NumOpacity
        )
    }
}

struct Strings {
    status_active: &'static str,
    status_off: &'static str,
    to_tray: &'static str,
    tab_clicker: &'static str,
    tab_options: &'static str,
    sec_speed: &'static str,
    random_range: &'static str,
    speed_label: &'static str,
    real_hold: &'static str,
    sec_activation: &'static str,
    hotkey_label: &'static str,
    press_key: &'static str,
    mode_label: &'static str,
    f7_reserved: &'static str,
    sec_click: &'static str,
    button_label: &'static str,
    type_label: &'static str,
    sec_position: &'static str,
    pos_cursor: &'static str,
    pos_fixed: &'static str,
    pick_point: &'static str,
    pick_prompt: &'static str,
    sec_autostop: &'static str,
    stop_none: &'static str,
    stop_clicks: &'static str,
    stop_time: &'static str,
    click_limit: &'static str,
    stop_after: &'static str,
    sec_overlay_tray: &'static str,
    show_overlay: &'static str,
    opacity: &'static str,
    close_to_tray: &'static str,
    footer_toggle: &'static str,
    footer_hold: &'static str,
    footer_exit: &'static str,
}

fn tr(lang: Language) -> Strings {
    match lang {
        Language::En => Strings {
            status_active: "ACTIVATED",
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
            press_key: "Press key... (Esc)",
            mode_label: "Mode",
            f7_reserved: "F7 is reserved for exiting",
            sec_click: "CLICK",
            button_label: "Button",
            type_label: "Type",
            sec_position: "CLICK POSITION",
            pos_cursor: "Cursor",
            pos_fixed: "Fixed point",
            pick_point: "Pick point",
            pick_prompt: "Click... (Esc)",
            sec_autostop: "AUTO-STOP",
            stop_none: "None",
            stop_clicks: "Clicks",
            stop_time: "Time",
            click_limit: "Click limit",
            stop_after: "Stop after",
            sec_overlay_tray: "OVERLAY & TRAY",
            show_overlay: "Show overlay",
            opacity: "Opacity",
            close_to_tray: "Close (X) minimizes to tray",
            footer_toggle: "Start / Stop",
            footer_hold: "Hold to click",
            footer_exit: "Exit",
        },
        Language::Pl => Strings {
            status_active: "AKTYWOWANY",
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
            press_key: "Naciśnij klawisz... (Esc)",
            mode_label: "Tryb",
            f7_reserved: "F7 jest zarezerwowane do zamykania",
            sec_click: "KLIKNIĘCIE",
            button_label: "Przycisk",
            type_label: "Typ",
            sec_position: "POZYCJA KLIKNIĘCIA",
            pos_cursor: "Kursor",
            pos_fixed: "Stały punkt",
            pick_point: "Wskaż punkt",
            pick_prompt: "Kliknij... (Esc)",
            sec_autostop: "AUTO-STOP",
            stop_none: "Brak",
            stop_clicks: "Kliknięcia",
            stop_time: "Czas",
            click_limit: "Limit kliknięć",
            stop_after: "Zatrzymaj po",
            sec_overlay_tray: "OVERLAY I ZASOBNIK",
            show_overlay: "Pokaż overlay",
            opacity: "Przezroczystość",
            close_to_tray: "Zamykanie (X) chowa do tray'a",
            footer_toggle: "Start / Stop",
            footer_hold: "Przytrzymaj",
            footer_exit: "Zamknij",
        },
    }
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

struct Palette {
    bg: Color,
    card: Color,
    border: Color,
    surface: Color,
    hover: Color,
    selected: Color,
    sel_border: Color,
    accent: Color,
    warn: Color,
    pill_active_bg: Color,
    pill_active_bd: Color,
    check_bg: Color,
    check_border: Color,
    track: Color,
    num_disabled_bg: Color,
    num_disabled_bd: Color,
    num_bg: Color,
    num_hover_bg: Color,
    num_focus_bg: Color,
    num_border: Color,
    dd_disabled_bg: Color,
    popup_bg: Color,
}

fn palette(theme: Theme) -> Palette {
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

unsafe fn apply_window_theme(hwnd: *mut c_void, theme: Theme) {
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

const RGB_TEXT: (u8, u8, u8) = (232, 236, 242);
const RGB_MUTED: (u8, u8, u8) = (142, 149, 162);
const RGB_ACCENT: (u8, u8, u8) = (46, 204, 113);
const RGB_WARN: (u8, u8, u8) = (245, 198, 92);

struct WindowState {
    shared: Arc<SharedState>,
    overlay: OverlayHandle,
    tray: TrayHandle,
    ui_handle: UiHandle,
    fonts: Fonts,
    canvas: Canvas,
    bgra_buf: Vec<u8>,
    scale: f32,
    dpi: u32,
    logical_h: f32,
    tab: ActiveTab,
    hovered: Option<ControlId>,
    tracking_mouse: bool,
    dropdown_open: bool,
    active_slider: Option<(ControlId, Rect)>,
    drag_num: Option<(ControlId, f32, i32, bool)>,
    focused_num: Option<(ControlId, String)>,
    hitboxes: Vec<(ControlId, Rect)>,
    popup_hitboxes: Vec<(ControlId, Rect)>,
}

thread_local! {
    static UI_STATE: RefCell<Option<WindowState>> = const { RefCell::new(None) };
}

impl WindowState {
    fn compute_content_height(&self, cfg: &AppConfig, has_hint: bool) -> f32 {
        let header_and_tabs: f32 = 12.0 + 30.0 + 10.0 + 30.0 + 10.0;
        let footer: f32 = 10.0 + 20.0 + 12.0;

        let speed_h: f32 = if cfg.random_cps { 136.0 } else { 105.0 };
        let act_h: f32 = if has_hint { 128.0 } else { 108.0 };
        let click_h: f32 = 108.0;
        let main_body = speed_h + 9.0 + act_h + 9.0 + click_h;

        let pos_h: f32 = if cfg.position_mode == ClickPositionMode::Fixed {
            108.0
        } else {
            74.0
        };
        let stop_h: f32 = if cfg.auto_stop_mode != AutoStopMode::None {
            106.0
        } else {
            74.0
        };
        let ov_h: f32 = if cfg.overlay_enabled { 136.0 } else { 104.0 };
        let options_body = pos_h + 9.0 + stop_h + 9.0 + ov_h;

        (header_and_tabs + main_body.max(options_body) + footer).ceil()
    }

    fn ensure_window_size(&mut self, hwnd: *mut c_void, desired_h: f32) {
        if (desired_h - self.logical_h).abs() < 1.0 {
            return;
        }
        self.logical_h = desired_h;
        let client_w = (WINDOW_W * self.scale).round() as i32;
        let client_h = (desired_h * self.scale).round() as i32;
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: client_w,
            bottom: client_h,
        };
        unsafe {
            AdjustWindowRectExForDpi(&mut rc, WINDOW_STYLE, 0, 0, self.dpi);
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                rc.right - rc.left,
                rc.bottom - rc.top,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        self.canvas = Canvas::new(client_w.max(1) as u32, client_h.max(1) as u32, self.scale);
    }

    fn apply_config_change(&self, hwnd: *mut c_void, old_cfg: &AppConfig, mut new_cfg: AppConfig) {
        new_cfg.sanitize();
        if new_cfg == *old_cfg {
            return;
        }
        if new_cfg.language != old_cfg.language {
            self.tray.set_language(new_cfg.language);
            self.overlay.set_language(new_cfg.language);
        }
        if new_cfg.theme != old_cfg.theme {
            self.overlay.set_theme(new_cfg.theme);
            unsafe {
                apply_window_theme(hwnd, new_cfg.theme);
            }
        }
        if new_cfg.overlay_position != old_cfg.overlay_position {
            self.overlay.set_position(new_cfg.overlay_position);
        }
        if (new_cfg.overlay_opacity - old_cfg.overlay_opacity).abs() > 0.001 {
            self.overlay.set_opacity(new_cfg.overlay_opacity);
        }
        if new_cfg.overlay_enabled != old_cfg.overlay_enabled {
            let clicking = self.shared.clicking.load(Ordering::Acquire);
            self.overlay
                .set_visible(clicking && new_cfg.overlay_enabled);
        }
        *self.shared.config.lock().unwrap() = new_cfg.clone();
        new_cfg.save();
    }

    fn get_numeric_val(&self, cfg: &AppConfig, id: ControlId) -> i32 {
        match id {
            ControlId::NumCps => cfg.cps as i32,
            ControlId::NumCpsMin => cfg.cps_min as i32,
            ControlId::NumCpsMax => cfg.cps_max as i32,
            ControlId::NumHoldMin => cfg.hold_min_ms as i32,
            ControlId::NumHoldMax => cfg.hold_max_ms as i32,
            ControlId::NumFixedX => cfg.fixed_x,
            ControlId::NumFixedY => cfg.fixed_y,
            ControlId::NumStopClicks => cfg.auto_stop_clicks as i32,
            ControlId::NumStopSeconds => cfg.auto_stop_seconds as i32,
            ControlId::NumOpacity => (cfg.overlay_opacity * 100.0).round() as i32,
            _ => 0,
        }
    }

    fn set_numeric_val(&self, cfg: &mut AppConfig, id: ControlId, val: i32) {
        match id {
            ControlId::NumCps => cfg.cps = val.clamp(1, 50) as u32,
            ControlId::NumCpsMin => {
                cfg.cps_min = val.clamp(1, 50) as u32;
                if cfg.cps_min > cfg.cps_max {
                    cfg.cps_max = cfg.cps_min;
                }
            }
            ControlId::NumCpsMax => {
                cfg.cps_max = val.clamp(1, 50) as u32;
                if cfg.cps_max < cfg.cps_min {
                    cfg.cps_min = cfg.cps_max;
                }
            }
            ControlId::NumHoldMin => {
                cfg.hold_min_ms = val.clamp(1, 150) as u32;
                if cfg.hold_min_ms > cfg.hold_max_ms {
                    cfg.hold_max_ms = cfg.hold_min_ms;
                }
            }
            ControlId::NumHoldMax => {
                cfg.hold_max_ms = val.clamp(1, 150) as u32;
                if cfg.hold_max_ms < cfg.hold_min_ms {
                    cfg.hold_min_ms = cfg.hold_max_ms;
                }
            }
            ControlId::NumFixedX => cfg.fixed_x = val.clamp(-10000, 10000),
            ControlId::NumFixedY => cfg.fixed_y = val.clamp(-10000, 10000),
            ControlId::NumStopClicks => cfg.auto_stop_clicks = val.clamp(1, 1_000_000) as u32,
            ControlId::NumStopSeconds => cfg.auto_stop_seconds = val.clamp(1, 86_400) as u32,
            ControlId::NumOpacity => {
                cfg.overlay_opacity = (val.clamp(25, 100) as f32) / 100.0;
            }
            _ => {}
        }
    }

    fn commit_focused_num(&mut self, hwnd: *mut c_void) {
        if let Some((id, text)) = self.focused_num.take() {
            if let Ok(val) = text.trim().parse::<i32>() {
                let old_cfg = self.shared.config.lock().unwrap().clone();
                let mut new_cfg = old_cfg.clone();
                self.set_numeric_val(&mut new_cfg, id, val);
                self.apply_config_change(hwnd, &old_cfg, new_cfg);
            }
        }
    }

    fn update_slider_from_x(&mut self, hwnd: *mut c_void, id: ControlId, rect: Rect, mx: f32) {
        let frac = ((mx - (rect.x + 6.0)) / (rect.w - 12.0).max(1.0)).clamp(0.0, 1.0);
        let old_cfg = self.shared.config.lock().unwrap().clone();
        let mut cfg = old_cfg.clone();
        match id {
            ControlId::SliderCps => {
                cfg.cps = (1.0 + frac * 49.0).round() as u32;
            }
            ControlId::SliderCpsMin => {
                cfg.cps_min = (1.0 + frac * 49.0).round() as u32;
                if cfg.cps_min > cfg.cps_max {
                    cfg.cps_max = cfg.cps_min;
                }
            }
            ControlId::SliderCpsMax => {
                cfg.cps_max = (1.0 + frac * 49.0).round() as u32;
                if cfg.cps_max < cfg.cps_min {
                    cfg.cps_min = cfg.cps_max;
                }
            }
            ControlId::SliderOpacity => {
                let pct = (25.0 + frac * 75.0).round();
                cfg.overlay_opacity = (pct / 100.0).clamp(0.25, 1.0);
            }
            _ => {}
        }
        self.apply_config_change(hwnd, &old_cfg, cfg);
    }

    fn hit_test(&self, mx: f32, my: f32) -> Option<(ControlId, Rect)> {
        if self.dropdown_open {
            for &(id, r) in self.popup_hitboxes.iter().rev() {
                if r.contains(mx, my) {
                    return Some((id, r));
                }
            }
        }
        for &(id, r) in self.hitboxes.iter().rev() {
            if r.contains(mx, my) {
                return Some((id, r));
            }
        }
        None
    }

    fn render(&mut self, hwnd: *mut c_void) {
        let cfg = self.shared.config.lock().unwrap().clone();
        let is_clicking = self.shared.clicking.load(Ordering::Acquire);
        let is_recording = self.shared.recording_hotkey.load(Ordering::Acquire);
        let is_picking = self.shared.picking_point.load(Ordering::Acquire);
        let recording_hint = *self.shared.recording_hint.lock().unwrap();
        let s = tr(cfg.language);

        let desired_h = self.compute_content_height(&cfg, recording_hint.is_some());
        self.ensure_window_size(hwnd, desired_h);

        let p = palette(cfg.theme);
        let col_bg = p.bg;
        let col_card = p.card;
        let col_border = p.border;
        let col_surface = p.surface;
        let col_hover = p.hover;
        let col_selected = p.selected;
        let col_sel_border = p.sel_border;
        let col_accent = p.accent;
        let col_warn = p.warn;

        self.hitboxes.clear();
        self.popup_hitboxes.clear();
        self.canvas.clear(col_bg);

        let pad = 12.0;
        let full_w = WINDOW_W - pad * 2.0;
        let mut y = pad;

        let status_txt = if is_clicking {
            s.status_active
        } else {
            s.status_off
        };
        let status_tw = self.canvas.measure_text(&self.fonts, true, 15.5, status_txt);
        let pill_w = 12.0 + 8.0 + 7.0 + status_tw + 12.0;
        let pill_r = Rect::new(pad, y + 1.0, pill_w, 28.0);
        let (pill_bg, pill_bd, dot_c, txt_c) = if is_clicking {
            (p.pill_active_bg, p.pill_active_bd, col_accent, RGB_ACCENT)
        } else {
            (col_card, col_border, rgba(142, 149, 162, 255), RGB_MUTED)
        };
        self.canvas.rounded_box(pill_r, 14.0, pill_bg, 1.0, pill_bd);
        self.canvas
            .fill_circle(pill_r.x + 15.0, pill_r.cy(), 3.8, dot_c);
        self.canvas.draw_text_left(
            &self.fonts,
            true,
            15.5,
            pill_r.x + 26.0,
            pill_r.cy(),
            status_txt,
            txt_c,
        );

        if is_clicking && cfg.auto_stop_mode != AutoStopMode::None {
            let progress = match cfg.auto_stop_mode {
                AutoStopMode::Clicks => {
                    let done = self.shared.session_clicks.load(Ordering::Relaxed);
                    format!("{}/{}", done, cfg.auto_stop_clicks)
                }
                AutoStopMode::Seconds => {
                    let elapsed = self
                        .shared
                        .session_start
                        .lock()
                        .unwrap()
                        .map(|t| t.elapsed().as_secs_f32())
                        .unwrap_or(0.0);
                    format!("{:.1}s/{}s", elapsed, cfg.auto_stop_seconds)
                }
                AutoStopMode::None => String::new(),
            };
            self.canvas.draw_text_left(
                &self.fonts,
                false,
                14.5,
                pill_r.right() + 8.0,
                pill_r.cy(),
                &progress,
                RGB_MUTED,
            );
        }

        let tray_w = 82.0;
        let tray_r = Rect::new(WINDOW_W - pad - tray_w, y + 1.0, tray_w, 28.0);
        let tray_hov = self.hovered == Some(ControlId::TrayBtn);
        self.canvas.rounded_box(
            tray_r,
            6.0,
            if tray_hov { col_hover } else { col_card },
            1.0,
            if tray_hov { col_sel_border } else { col_border },
        );
        self.canvas.draw_text_centered(
            &self.fonts,
            false,
            15.5,
            tray_r.cx(),
            tray_r.cy(),
            s.to_tray,
            if tray_hov { RGB_TEXT } else { RGB_MUTED },
        );
        self.hitboxes.push((ControlId::TrayBtn, tray_r));

        let flag_btn_r = Rect::new(tray_r.x - 6.0 - 38.0, y + 1.0, 38.0, 28.0);
        let flag_hov = self.hovered == Some(ControlId::FlagBtn);
        self.canvas.rounded_box(
            flag_btn_r,
            6.0,
            if flag_hov { col_hover } else { col_card },
            1.0,
            if flag_hov { col_sel_border } else { col_border },
        );
        self.canvas.draw_flag(
            Rect::new(flag_btn_r.cx() - 10.0, flag_btn_r.cy() - 6.5, 20.0, 13.0),
            cfg.language,
        );
        self.hitboxes.push((ControlId::FlagBtn, flag_btn_r));

        let theme_w = 54.0;
        let theme_r = Rect::new(flag_btn_r.x - 6.0 - theme_w, y + 1.0, theme_w, 28.0);
        let theme_hov = self.hovered == Some(ControlId::ThemeBtn);
        let theme_label = match cfg.theme {
            Theme::Oled => "OLED",
            Theme::Dark => "Dark",
        };
        self.canvas.rounded_box(
            theme_r,
            6.0,
            if theme_hov { col_hover } else { col_card },
            1.0,
            if theme_hov { col_sel_border } else { col_border },
        );
        self.canvas.draw_text_centered(
            &self.fonts,
            true,
            13.5,
            theme_r.cx(),
            theme_r.cy(),
            theme_label,
            if theme_hov { RGB_TEXT } else { RGB_MUTED },
        );
        self.hitboxes.push((ControlId::ThemeBtn, theme_r));

        y += 30.0 + 10.0;

        let tab_w = (full_w - 6.0) * 0.5;
        self.draw_seg(
            Rect::new(pad, y, tab_w, 30.0),
            s.tab_clicker,
            self.tab == ActiveTab::Main,
            ControlId::TabClicker,
        );
        self.draw_seg(
            Rect::new(pad + tab_w + 6.0, y, tab_w, 30.0),
            s.tab_options,
            self.tab == ActiveTab::Options,
            ControlId::TabOptions,
        );
        y += 30.0 + 10.0;

        let cx = pad + 12.0;
        let cw = full_w - 24.0;
        let mut overlay_dropdown_anchor: Option<Rect> = None;

        match self.tab {
            ActiveTab::Main => {
                let speed_h = if cfg.random_cps { 136.0 } else { 105.0 };
                self.canvas
                    .rounded_box(Rect::new(pad, y, full_w, speed_h), 9.0, col_card, 1.0, col_border);

                let row1_cy = y + 19.0;
                self.canvas.draw_text_left(
                    &self.fonts,
                    true,
                    13.5,
                    cx,
                    row1_cy,
                    s.sec_speed,
                    RGB_MUTED,
                );
                let rand_tw = self
                    .canvas
                    .measure_text(&self.fonts, false, 16.5, s.random_range);
                let rand_r = Rect::new(
                    cx + cw - (17.0 + 7.0 + rand_tw),
                    row1_cy - 10.0,
                    17.0 + 7.0 + rand_tw,
                    20.0,
                );
                self.draw_checkbox(rand_r, s.random_range, cfg.random_cps, ControlId::CheckRandomCps);

                let mut ry = y + 40.0;
                if cfg.random_cps {
                    self.draw_slider_row(
                        cx,
                        ry,
                        cw,
                        "Min",
                        cfg.cps_min,
                        1,
                        50,
                        "CPS",
                        ControlId::SliderCpsMin,
                        ControlId::NumCpsMin,
                    );
                    ry += 31.0;
                    self.draw_slider_row(
                        cx,
                        ry,
                        cw,
                        "Max",
                        cfg.cps_max,
                        1,
                        50,
                        "CPS",
                        ControlId::SliderCpsMax,
                        ControlId::NumCpsMax,
                    );
                    ry += 31.0;
                } else {
                    self.draw_slider_row(
                        cx,
                        ry,
                        cw,
                        s.speed_label,
                        cfg.cps,
                        1,
                        50,
                        "CPS",
                        ControlId::SliderCps,
                        ControlId::NumCps,
                    );
                    ry += 31.0;
                }

                let hold_tw = self
                    .canvas
                    .measure_text(&self.fonts, false, 16.5, s.real_hold);
                let hold_chk_r = Rect::new(cx, ry, 17.0 + 7.0 + hold_tw, 24.0);
                self.draw_checkbox(
                    hold_chk_r,
                    s.real_hold,
                    cfg.real_hold_duration,
                    ControlId::CheckRealHold,
                );

                let num_w = 56.0;
                let max_r = Rect::new(cx + cw - num_w, ry - 1.0, num_w, 25.0);
                let min_r = Rect::new(max_r.x - 14.0 - num_w, ry - 1.0, num_w, 25.0);
                self.canvas.draw_text_centered(
                    &self.fonts,
                    false,
                    16.0,
                    min_r.right() + 7.0,
                    min_r.cy(),
                    "–",
                    RGB_MUTED,
                );
                self.draw_numeric_box(
                    min_r,
                    ControlId::NumHoldMin,
                    cfg.hold_min_ms as i32,
                    "ms",
                    cfg.real_hold_duration,
                );
                self.draw_numeric_box(
                    max_r,
                    ControlId::NumHoldMax,
                    cfg.hold_max_ms as i32,
                    "ms",
                    cfg.real_hold_duration,
                );

                y += speed_h + 9.0;

                let act_h = if recording_hint.is_some() { 128.0 } else { 108.0 };
                self.canvas
                    .rounded_box(Rect::new(pad, y, full_w, act_h), 9.0, col_card, 1.0, col_border);
                self.canvas.draw_text_left(
                    &self.fonts,
                    true,
                    13.5,
                    cx,
                    y + 18.0,
                    s.sec_activation,
                    RGB_MUTED,
                );

                let label_w = 72.0;
                let field_x = cx + label_w;
                let field_w = cw - label_w;
                let hk_r = Rect::new(field_x, y + 32.0, field_w, 28.0);
                self.canvas.draw_text_left(
                    &self.fonts,
                    false,
                    16.5,
                    cx,
                    hk_r.cy(),
                    s.hotkey_label,
                    RGB_MUTED,
                );

                let hk_hov = self.hovered == Some(ControlId::BtnHotkey);
                let hk_text = if is_recording {
                    let (ctrl, alt, shift) = current_modifiers();
                    let mut parts = Vec::new();
                    if ctrl {
                        parts.push("Ctrl");
                    }
                    if alt {
                        parts.push("Alt");
                    }
                    if shift {
                        parts.push("Shift");
                    }
                    if parts.is_empty() {
                        s.press_key.to_string()
                    } else {
                        format!("{} + ...", parts.join(" + "))
                    }
                } else {
                    cfg.hotkey.display(cfg.language)
                };
                self.canvas.rounded_box(
                    hk_r,
                    6.0,
                    if hk_hov { col_hover } else { col_surface },
                    1.0,
                    if is_recording {
                        col_warn
                    } else if hk_hov {
                        col_sel_border
                    } else {
                        col_border
                    },
                );
                self.canvas.draw_text_centered(
                    &self.fonts,
                    !is_recording,
                    16.0,
                    hk_r.cx(),
                    hk_r.cy(),
                    &hk_text,
                    if is_recording { RGB_WARN } else { RGB_TEXT },
                );
                self.hitboxes.push((ControlId::BtnHotkey, hk_r));

                let mode_y = y + 66.0;
                self.canvas.draw_text_left(
                    &self.fonts,
                    false,
                    16.5,
                    cx,
                    mode_y + 14.0,
                    s.mode_label,
                    RGB_MUTED,
                );
                let half_fw = (field_w - 6.0) * 0.5;
                self.draw_seg(
                    Rect::new(field_x, mode_y, half_fw, 28.0),
                    "Toggle",
                    cfg.trigger_mode == TriggerMode::Toggle,
                    ControlId::ModeToggle,
                );
                self.draw_seg(
                    Rect::new(field_x + half_fw + 6.0, mode_y, half_fw, 28.0),
                    "Hold",
                    cfg.trigger_mode == TriggerMode::Hold,
                    ControlId::ModeHold,
                );

                if let Some(RecordingHint::F7Reserved) = recording_hint {
                    self.canvas.draw_text_left(
                        &self.fonts,
                        false,
                        14.0,
                        cx,
                        y + 110.0,
                        s.f7_reserved,
                        RGB_WARN,
                    );
                }

                y += act_h + 9.0;

                let click_h = 108.0;
                self.canvas.rounded_box(
                    Rect::new(pad, y, full_w, click_h),
                    9.0,
                    col_card,
                    1.0,
                    col_border,
                );
                self.canvas.draw_text_left(
                    &self.fonts,
                    true,
                    13.5,
                    cx,
                    y + 18.0,
                    s.sec_click,
                    RGB_MUTED,
                );

                let btn_y = y + 32.0;
                self.canvas.draw_text_left(
                    &self.fonts,
                    false,
                    16.5,
                    cx,
                    btn_y + 14.0,
                    s.button_label,
                    RGB_MUTED,
                );
                let third_fw = (field_w - 12.0) / 3.0;
                let btns = [
                    (ClickButton::Left, ControlId::BtnLeft),
                    (ClickButton::Right, ControlId::BtnRight),
                    (ClickButton::Middle, ControlId::BtnMiddle),
                ];
                for (i, (b, cid)) in btns.iter().enumerate() {
                    let bx = field_x + i as f32 * (third_fw + 6.0);
                    self.draw_seg(
                        Rect::new(bx, btn_y, third_fw, 28.0),
                        b.label(cfg.language),
                        cfg.click_button == *b,
                        *cid,
                    );
                }

                let type_y = y + 66.0;
                self.canvas.draw_text_left(
                    &self.fonts,
                    false,
                    16.5,
                    cx,
                    type_y + 14.0,
                    s.type_label,
                    RGB_MUTED,
                );
                self.draw_seg(
                    Rect::new(field_x, type_y, half_fw, 28.0),
                    ClickType::Single.label(cfg.language),
                    cfg.click_type == ClickType::Single,
                    ControlId::TypeSingle,
                );
                self.draw_seg(
                    Rect::new(field_x + half_fw + 6.0, type_y, half_fw, 28.0),
                    ClickType::Double.label(cfg.language),
                    cfg.click_type == ClickType::Double,
                    ControlId::TypeDouble,
                );
            }

            ActiveTab::Options => {
                let pos_h = if cfg.position_mode == ClickPositionMode::Fixed {
                    108.0
                } else {
                    74.0
                };
                self.canvas
                    .rounded_box(Rect::new(pad, y, full_w, pos_h), 9.0, col_card, 1.0, col_border);
                self.canvas.draw_text_left(
                    &self.fonts,
                    true,
                    13.5,
                    cx,
                    y + 18.0,
                    s.sec_position,
                    RGB_MUTED,
                );

                let half_cw = (cw - 6.0) * 0.5;
                self.draw_seg(
                    Rect::new(cx, y + 32.0, half_cw, 28.0),
                    s.pos_cursor,
                    cfg.position_mode == ClickPositionMode::Cursor,
                    ControlId::PosCursor,
                );
                self.draw_seg(
                    Rect::new(cx + half_cw + 6.0, y + 32.0, half_cw, 28.0),
                    s.pos_fixed,
                    cfg.position_mode == ClickPositionMode::Fixed,
                    ControlId::PosFixed,
                );

                if cfg.position_mode == ClickPositionMode::Fixed {
                    let row_y = y + 68.0;
                    self.canvas
                        .draw_text_left(&self.fonts, false, 16.5, cx, row_y + 13.0, "X", RGB_MUTED);
                    self.draw_numeric_box(
                        Rect::new(cx + 18.0, row_y, 52.0, 26.0),
                        ControlId::NumFixedX,
                        cfg.fixed_x,
                        "",
                        true,
                    );
                    self.canvas.draw_text_left(
                        &self.fonts,
                        false,
                        16.5,
                        cx + 80.0,
                        row_y + 13.0,
                        "Y",
                        RGB_MUTED,
                    );
                    self.draw_numeric_box(
                        Rect::new(cx + 98.0, row_y, 52.0, 26.0),
                        ControlId::NumFixedY,
                        cfg.fixed_y,
                        "",
                        true,
                    );

                    let pick_w = 124.0;
                    let pick_r = Rect::new(cx + cw - pick_w, row_y, pick_w, 26.0);
                    let pick_hov = self.hovered == Some(ControlId::BtnPickPoint);
                    self.canvas.rounded_box(
                        pick_r,
                        6.0,
                        if pick_hov { col_hover } else { col_surface },
                        1.0,
                        if is_picking {
                            col_warn
                        } else if pick_hov {
                            col_sel_border
                        } else {
                            col_border
                        },
                    );
                    self.canvas.draw_text_centered(
                        &self.fonts,
                        false,
                        15.0,
                        pick_r.cx(),
                        pick_r.cy(),
                        if is_picking {
                            s.pick_prompt
                        } else {
                            s.pick_point
                        },
                        if is_picking { RGB_WARN } else { RGB_TEXT },
                    );
                    self.hitboxes.push((ControlId::BtnPickPoint, pick_r));
                }

                y += pos_h + 9.0;

                let stop_h = if cfg.auto_stop_mode != AutoStopMode::None {
                    106.0
                } else {
                    74.0
                };
                self.canvas.rounded_box(
                    Rect::new(pad, y, full_w, stop_h),
                    9.0,
                    col_card,
                    1.0,
                    col_border,
                );
                self.canvas.draw_text_left(
                    &self.fonts,
                    true,
                    13.5,
                    cx,
                    y + 18.0,
                    s.sec_autostop,
                    RGB_MUTED,
                );

                let third_cw = (cw - 12.0) / 3.0;
                self.draw_seg(
                    Rect::new(cx, y + 32.0, third_cw, 28.0),
                    s.stop_none,
                    cfg.auto_stop_mode == AutoStopMode::None,
                    ControlId::StopNone,
                );
                self.draw_seg(
                    Rect::new(cx + third_cw + 6.0, y + 32.0, third_cw, 28.0),
                    s.stop_clicks,
                    cfg.auto_stop_mode == AutoStopMode::Clicks,
                    ControlId::StopClicks,
                );
                self.draw_seg(
                    Rect::new(cx + (third_cw + 6.0) * 2.0, y + 32.0, third_cw, 28.0),
                    s.stop_time,
                    cfg.auto_stop_mode == AutoStopMode::Seconds,
                    ControlId::StopSeconds,
                );

                match cfg.auto_stop_mode {
                    AutoStopMode::Clicks => {
                        let ry = y + 68.0;
                        self.canvas.draw_text_left(
                            &self.fonts,
                            false,
                            16.5,
                            cx,
                            ry + 12.5,
                            s.click_limit,
                            RGB_MUTED,
                        );
                        self.draw_numeric_box(
                            Rect::new(cx + cw - 68.0, ry, 68.0, 25.0),
                            ControlId::NumStopClicks,
                            cfg.auto_stop_clicks as i32,
                            "",
                            true,
                        );
                    }
                    AutoStopMode::Seconds => {
                        let ry = y + 68.0;
                        self.canvas.draw_text_left(
                            &self.fonts,
                            false,
                            16.5,
                            cx,
                            ry + 12.5,
                            s.stop_after,
                            RGB_MUTED,
                        );
                        self.draw_numeric_box(
                            Rect::new(cx + cw - 68.0, ry, 68.0, 25.0),
                            ControlId::NumStopSeconds,
                            cfg.auto_stop_seconds as i32,
                            "s",
                            true,
                        );
                    }
                    AutoStopMode::None => {}
                }

                y += stop_h + 9.0;

                let ov_h = if cfg.overlay_enabled { 136.0 } else { 104.0 };
                self.canvas
                    .rounded_box(Rect::new(pad, y, full_w, ov_h), 9.0, col_card, 1.0, col_border);
                self.canvas.draw_text_left(
                    &self.fonts,
                    true,
                    13.5,
                    cx,
                    y + 18.0,
                    s.sec_overlay_tray,
                    RGB_MUTED,
                );

                let row1_y = y + 33.0;
                let ov_tw = self
                    .canvas
                    .measure_text(&self.fonts, false, 16.5, s.show_overlay);
                self.draw_checkbox(
                    Rect::new(cx, row1_y + 2.0, 17.0 + 7.0 + ov_tw, 24.0),
                    s.show_overlay,
                    cfg.overlay_enabled,
                    ControlId::CheckOverlay,
                );

                let dd_w = 148.0;
                let dd_r = Rect::new(cx + cw - dd_w, row1_y, dd_w, 28.0);
                let dd_hov = self.hovered == Some(ControlId::DropdownOverlayPos);
                let dd_fill = if !cfg.overlay_enabled {
                    p.dd_disabled_bg
                } else if self.dropdown_open {
                    col_selected
                } else if dd_hov {
                    col_hover
                } else {
                    col_surface
                };
                self.canvas.rounded_box(
                    dd_r,
                    6.0,
                    dd_fill,
                    1.0,
                    if self.dropdown_open || (dd_hov && cfg.overlay_enabled) {
                        col_sel_border
                    } else {
                        col_border
                    },
                );
                self.canvas.draw_text_left(
                    &self.fonts,
                    false,
                    15.5,
                    dd_r.x + 10.0,
                    dd_r.cy(),
                    cfg.overlay_position.label(cfg.language),
                    if cfg.overlay_enabled {
                        RGB_TEXT
                    } else {
                        RGB_MUTED
                    },
                );
                self.canvas.draw_chevron_down(
                    dd_r.right() - 13.0,
                    dd_r.cy(),
                    3.8,
                    rgba(142, 149, 162, 255),
                );
                if cfg.overlay_enabled {
                    self.hitboxes.push((ControlId::DropdownOverlayPos, dd_r));
                    overlay_dropdown_anchor = Some(dd_r);
                }

                let mut next_y = y + 70.0;
                if cfg.overlay_enabled {
                    let pct = (cfg.overlay_opacity * 100.0).round() as u32;
                    self.draw_slider_row(
                        cx,
                        next_y,
                        cw,
                        s.opacity,
                        pct,
                        25,
                        100,
                        "%",
                        ControlId::SliderOpacity,
                        ControlId::NumOpacity,
                    );
                    next_y += 32.0;
                }

                let ctt_tw = self
                    .canvas
                    .measure_text(&self.fonts, false, 16.5, s.close_to_tray);
                self.draw_checkbox(
                    Rect::new(cx, next_y, 17.0 + 7.0 + ctt_tw, 24.0),
                    s.close_to_tray,
                    cfg.close_to_tray,
                    ControlId::CheckCloseToTray,
                );
            }
        }

        let mode_txt = match cfg.trigger_mode {
            TriggerMode::Toggle => s.footer_toggle,
            TriggerMode::Hold => s.footer_hold,
        };
        let footer = format!(
            "[{}] {}   •   [F7] {}",
            cfg.hotkey.display(cfg.language),
            mode_txt,
            s.footer_exit
        );
        self.canvas.draw_text_centered(
            &self.fonts,
            false,
            14.0,
            WINDOW_W * 0.5,
            self.logical_h - 21.0,
            &footer,
            RGB_MUTED,
        );

        if self.dropdown_open {
            if let Some(anchor) = overlay_dropdown_anchor {
                let item_h = 28.0;
                let popup_h = item_h * OverlayPosition::ALL.len() as f32 + 6.0;
                let popup_r = Rect::new(anchor.x, anchor.y - popup_h - 4.0, anchor.w, popup_h);
                self.canvas.rounded_box(
                    popup_r,
                    7.0,
                    p.popup_bg,
                    1.0,
                    col_sel_border,
                );
                for (i, pos) in OverlayPosition::ALL.iter().enumerate() {
                    let item_r = Rect::new(
                        popup_r.x + 3.0,
                        popup_r.y + 3.0 + i as f32 * item_h,
                        popup_r.w - 6.0,
                        item_h,
                    );
                    let cid = ControlId::DropdownItem(pos.to_u8());
                    let is_cur = cfg.overlay_position == *pos;
                    let is_hov = self.hovered == Some(cid);
                    if is_hov || is_cur {
                        self.canvas.fill_rounded_rect(
                            item_r,
                            5.0,
                            if is_hov { col_hover } else { col_selected },
                        );
                    }
                    self.canvas.draw_text_left(
                        &self.fonts,
                        is_cur,
                        15.5,
                        item_r.x + 10.0,
                        item_r.cy(),
                        pos.label(cfg.language),
                        if is_cur || is_hov {
                            RGB_TEXT
                        } else {
                            RGB_MUTED
                        },
                    );
                    self.popup_hitboxes.push((cid, item_r));
                }
            } else {
                self.dropdown_open = false;
            }
        }
    }

    fn draw_seg(&mut self, r: Rect, label: &str, selected: bool, id: ControlId) {
        let p = palette(self.shared.config.lock().unwrap().theme);
        let hov = self.hovered == Some(id);
        let fill = if selected {
            p.selected
        } else if hov {
            p.hover
        } else {
            p.surface
        };
        let border = if selected || hov {
            p.sel_border
        } else {
            p.border
        };
        self.canvas.rounded_box(r, 6.0, fill, 1.0, border);
        self.canvas.draw_text_centered(
            &self.fonts,
            selected,
            16.0,
            r.cx(),
            r.cy(),
            label,
            if selected || hov { RGB_TEXT } else { RGB_MUTED },
        );
        self.hitboxes.push((id, r));
    }

    fn draw_checkbox(&mut self, r: Rect, label: &str, checked: bool, id: ControlId) {
        let p = palette(self.shared.config.lock().unwrap().theme);
        let hov = self.hovered == Some(id);
        let box_r = Rect::new(r.x, r.cy() - 8.5, 17.0, 17.0);
        let fill = if checked {
            p.check_bg
        } else if hov {
            p.hover
        } else {
            p.surface
        };
        let border = if checked {
            rgba(46, 204, 113, 190)
        } else if hov {
            p.sel_border
        } else {
            p.check_border
        };
        self.canvas.rounded_box(box_r, 4.0, fill, 1.0, border);
        if checked {
            self.canvas
                .draw_checkmark(box_r, rgba(46, 204, 113, 255));
        }
        self.canvas.draw_text_left(
            &self.fonts,
            false,
            16.5,
            box_r.right() + 7.0,
            r.cy(),
            label,
            if checked || hov { RGB_TEXT } else { RGB_MUTED },
        );
        self.hitboxes.push((id, r));
    }

    fn draw_slider_row(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        value: u32,
        min: u32,
        max: u32,
        suffix: &str,
        slider_id: ControlId,
        num_id: ControlId,
    ) {
        let cy = y + 11.5;
        self.canvas
            .draw_text_left(&self.fonts, false, 16.5, x, cy, label, RGB_MUTED);

        let box_w = if suffix == "%" { 50.0 } else { 62.0 };
        let val_r = Rect::new(x + w - box_w, y - 1.0, box_w, 25.0);
        self.draw_numeric_box(val_r, num_id, value as i32, suffix, true);

        let label_w = self.canvas.measure_text(&self.fonts, false, 16.5, label);
        let slider_x = (x + label_w + 12.0).max(x + 56.0);
        let slider_w = (val_r.x - 10.0 - slider_x).max(80.0);
        let slider_r = Rect::new(slider_x, y + 1.0, slider_w, 21.0);

        let frac = if max > min {
            (value.saturating_sub(min)) as f32 / (max - min) as f32
        } else {
            0.0
        }
        .clamp(0.0, 1.0);

        let active = self.active_slider.map(|(aid, _)| aid) == Some(slider_id);
        let hov = self.hovered == Some(slider_id) || active;

        let p = palette(self.shared.config.lock().unwrap().theme);
        let track_r = Rect::new(slider_r.x + 6.0, cy - 2.5, slider_r.w - 12.0, 5.0);
        self.canvas.fill_rounded_rect(track_r, 2.5, p.track);

        let fill_w = (track_r.w * frac).max(0.0);
        if fill_w > 1.0 {
            self.canvas.fill_rounded_rect(
                Rect::new(track_r.x, track_r.y, fill_w, track_r.h),
                2.5,
                rgba(86, 100, 128, 255),
            );
        }

        let thumb_x = track_r.x + fill_w;
        let thumb_r = if active { 6.8 } else if hov { 6.3 } else { 5.8 };
        self.canvas.fill_circle(
            thumb_x,
            cy,
            thumb_r,
            if hov {
                rgba(232, 236, 242, 255)
            } else {
                rgba(195, 202, 214, 255)
            },
        );

        self.hitboxes.push((slider_id, slider_r));
    }

    fn draw_numeric_box(
        &mut self,
        r: Rect,
        id: ControlId,
        val: i32,
        suffix: &str,
        enabled: bool,
    ) {
        let p = palette(self.shared.config.lock().unwrap().theme);
        let focused = self.focused_num.as_ref().map(|(fid, _)| *fid) == Some(id);
        let hov = enabled && (self.hovered == Some(id) || focused);
        let fill = if !enabled {
            p.num_disabled_bg
        } else if focused {
            p.num_focus_bg
        } else if hov {
            p.num_hover_bg
        } else {
            p.num_bg
        };
        let border = if !enabled {
            p.num_disabled_bd
        } else if focused {
            rgba(105, 118, 148, 255)
        } else if hov {
            p.sel_border
        } else {
            p.num_border
        };

        self.canvas.rounded_box(r, 7.5, fill, 1.0, border);
        let txt = if let Some((fid, ref buf)) = self.focused_num {
            if fid == id {
                format!("{}|", buf)
            } else if suffix.is_empty() {
                val.to_string()
            } else if suffix == "%" {
                format!("{}%", val)
            } else {
                format!("{} {}", val, suffix)
            }
        } else if suffix.is_empty() {
            val.to_string()
        } else if suffix == "%" {
            format!("{}%", val)
        } else {
            format!("{} {}", val, suffix)
        };

        self.canvas.draw_text_centered(
            &self.fonts,
            false,
            17.0,
            r.cx(),
            r.cy(),
            &txt,
            if enabled { RGB_TEXT } else { RGB_MUTED },
        );

        if enabled {
            self.hitboxes.push((id, r));
        }
    }

    fn blit_to_hdc(&mut self, hdc: *mut c_void) {
        let w = self.canvas.pixmap.width();
        let h = self.canvas.pixmap.height();
        let src = self.canvas.pixmap.data();
        if self.bgra_buf.len() != src.len() {
            self.bgra_buf.resize(src.len(), 0);
        }
        for (dst_px, src_px) in self
            .bgra_buf
            .chunks_exact_mut(4)
            .zip(src.chunks_exact(4))
        {
            dst_px[0] = src_px[2];
            dst_px[1] = src_px[1];
            dst_px[2] = src_px[0];
            dst_px[3] = 255;
        }

        let bmi = BITMAPINFO {
            bmi_header: BITMAPINFOHEADER {
                bi_size: size_of::<BITMAPINFOHEADER>() as u32,
                bi_width: w as i32,
                bi_height: -(h as i32),
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };

        unsafe {
            StretchDIBits(
                hdc,
                0,
                0,
                w as i32,
                h as i32,
                0,
                0,
                w as i32,
                h as i32,
                self.bgra_buf.as_ptr() as *const c_void,
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }

    fn handle_click(&mut self, hwnd: *mut c_void, id: ControlId, rect: Rect, mx: f32) {
        if id != ControlId::DropdownOverlayPos && !matches!(id, ControlId::DropdownItem(_)) {
            self.dropdown_open = false;
        }
        if !id.is_numeric() {
            self.commit_focused_num(hwnd);
        }

        let old_cfg = self.shared.config.lock().unwrap().clone();
        let mut cfg = old_cfg.clone();

        match id {
            ControlId::ThemeBtn => {
                cfg.theme = match cfg.theme {
                    Theme::Oled => Theme::Dark,
                    Theme::Dark => Theme::Oled,
                };
            }
            ControlId::FlagBtn => {
                cfg.language = match cfg.language {
                    Language::En => Language::Pl,
                    Language::Pl => Language::En,
                };
            }
            ControlId::TrayBtn => {
                unsafe {
                    ShowWindow(hwnd, SW_HIDE);
                }
                trim_working_set();
                return;
            }
            ControlId::TabClicker => {
                self.tab = ActiveTab::Main;
            }
            ControlId::TabOptions => {
                self.tab = ActiveTab::Options;
            }
            ControlId::CheckRandomCps => {
                cfg.random_cps = !cfg.random_cps;
            }
            ControlId::CheckRealHold => {
                cfg.real_hold_duration = !cfg.real_hold_duration;
            }
            ControlId::BtnHotkey => {
                let is_rec = self.shared.recording_hotkey.load(Ordering::Acquire);
                let next = !is_rec;
                if next {
                    self.shared
                        .set_clicking(false, &self.overlay, &self.ui_handle);
                    self.shared.picking_point.store(false, Ordering::Release);
                }
                *self.shared.recording_hint.lock().unwrap() = None;
                self.shared.recording_hotkey.store(next, Ordering::Release);
            }
            ControlId::ModeToggle => cfg.trigger_mode = TriggerMode::Toggle,
            ControlId::ModeHold => cfg.trigger_mode = TriggerMode::Hold,
            ControlId::BtnLeft => cfg.click_button = ClickButton::Left,
            ControlId::BtnRight => cfg.click_button = ClickButton::Right,
            ControlId::BtnMiddle => cfg.click_button = ClickButton::Middle,
            ControlId::TypeSingle => cfg.click_type = ClickType::Single,
            ControlId::TypeDouble => cfg.click_type = ClickType::Double,
            ControlId::PosCursor => cfg.position_mode = ClickPositionMode::Cursor,
            ControlId::PosFixed => cfg.position_mode = ClickPositionMode::Fixed,
            ControlId::BtnPickPoint => {
                let is_pick = self.shared.picking_point.load(Ordering::Acquire);
                let next = !is_pick;
                if next {
                    self.shared
                        .set_clicking(false, &self.overlay, &self.ui_handle);
                    self.shared
                        .recording_hotkey
                        .store(false, Ordering::Release);
                }
                self.shared.picking_point.store(next, Ordering::Release);
            }
            ControlId::StopNone => cfg.auto_stop_mode = AutoStopMode::None,
            ControlId::StopClicks => cfg.auto_stop_mode = AutoStopMode::Clicks,
            ControlId::StopSeconds => cfg.auto_stop_mode = AutoStopMode::Seconds,
            ControlId::CheckOverlay => {
                cfg.overlay_enabled = !cfg.overlay_enabled;
                if !cfg.overlay_enabled {
                    self.dropdown_open = false;
                }
            }
            ControlId::DropdownOverlayPos => {
                self.dropdown_open = !self.dropdown_open;
            }
            ControlId::DropdownItem(v) => {
                cfg.overlay_position = OverlayPosition::from_u8(v);
                self.dropdown_open = false;
            }
            ControlId::CheckCloseToTray => {
                cfg.close_to_tray = !cfg.close_to_tray;
            }
            id if id.is_slider() => {
                self.active_slider = Some((id, rect));
                unsafe {
                    SetCapture(hwnd);
                }
                self.update_slider_from_x(hwnd, id, rect, mx);
                return;
            }
            id if id.is_numeric() => {
                let cur_val = self.get_numeric_val(&cfg, id);
                self.drag_num = Some((id, mx, cur_val, false));
                unsafe {
                    SetCapture(hwnd);
                }
                return;
            }
            _ => {}
        }

        self.apply_config_change(hwnd, &old_cfg, cfg);
    }
}

fn lparam_xy(lparam: isize, scale: f32) -> (f32, f32) {
    let x = (lparam & 0xFFFF) as i16 as f32 / scale;
    let y = ((lparam >> 16) & 0xFFFF) as i16 as f32 / scale;
    (x, y)
}

unsafe fn invalidate(hwnd: *mut c_void) {
    InvalidateRect(hwnd, null(), 0);
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: *mut c_void,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_APP_REPAINT => {
            invalidate(hwnd);
            return 0;
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            UI_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.render(hwnd);
                    st.blit_to_hdc(hdc);
                }
            });
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_MOUSEMOVE => {
            let mut need_repaint = false;
            UI_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if !st.tracking_mouse {
                        let mut tme = TRACKMOUSEEVENT {
                            cb_size: size_of::<TRACKMOUSEEVENT>() as u32,
                            dw_flags: TME_LEAVE,
                            hwnd_track: hwnd,
                            dw_hover_time: 0,
                        };
                        TrackMouseEvent(&mut tme);
                        st.tracking_mouse = true;
                    }

                    let (mx, my) = lparam_xy(lparam, st.scale);

                    if let Some((sid, srect)) = st.active_slider {
                        st.update_slider_from_x(hwnd, sid, srect, mx);
                        need_repaint = true;
                        return;
                    }

                    if let Some((nid, start_x, start_val, mut dragged)) = st.drag_num {
                        let dx = mx - start_x;
                        if dx.abs() > 3.0 {
                            dragged = true;
                            st.drag_num = Some((nid, start_x, start_val, true));
                            st.focused_num = None;
                        }
                        if dragged {
                            let step = match nid {
                                ControlId::NumStopClicks => 5.0,
                                ControlId::NumFixedX | ControlId::NumFixedY => 2.0,
                                _ => 0.5,
                            };
                            let new_val = start_val + (dx * step).round() as i32;
                            let old_cfg = st.shared.config.lock().unwrap().clone();
                            let mut cfg = old_cfg.clone();
                            st.set_numeric_val(&mut cfg, nid, new_val);
                            st.apply_config_change(hwnd, &old_cfg, cfg);
                            need_repaint = true;
                        }
                        return;
                    }

                    let next_hov = st.hit_test(mx, my).map(|(id, _)| id);
                    if next_hov != st.hovered {
                        st.hovered = next_hov;
                        need_repaint = true;
                    }
                }
            });
            if need_repaint {
                invalidate(hwnd);
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            let mut need_repaint = false;
            UI_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.tracking_mouse = false;
                    if st.hovered.take().is_some() {
                        need_repaint = true;
                    }
                }
            });
            if need_repaint {
                invalidate(hwnd);
            }
            return 0;
        }
        WM_LBUTTONDOWN => {
            UI_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    let (mx, my) = lparam_xy(lparam, st.scale);
                    if let Some((id, rect)) = st.hit_test(mx, my) {
                        st.handle_click(hwnd, id, rect, mx);
                    } else {
                        st.dropdown_open = false;
                        st.commit_focused_num(hwnd);
                    }
                }
            });
            invalidate(hwnd);
            return 0;
        }
        WM_LBUTTONUP => {
            let mut need_repaint = false;
            UI_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if st.active_slider.take().is_some() {
                        ReleaseCapture();
                        need_repaint = true;
                    }
                    if let Some((nid, _, start_val, dragged)) = st.drag_num.take() {
                        ReleaseCapture();
                        if !dragged {
                            st.focused_num = Some((nid, start_val.to_string()));
                        }
                        need_repaint = true;
                    }
                }
            });
            if need_repaint {
                invalidate(hwnd);
            }
            return 0;
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) as i16) as i32;
            let dir = if delta > 0 { 1 } else { -1 };
            let mut need_repaint = false;
            UI_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    let mut pt = POINT {
                        x: (lparam & 0xFFFF) as i16 as i32,
                        y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
                    };
                    ScreenToClient(hwnd, &mut pt);
                    let mx = pt.x as f32 / st.scale;
                    let my = pt.y as f32 / st.scale;
                    if let Some((id, _)) = st.hit_test(mx, my) {
                        let old_cfg = st.shared.config.lock().unwrap().clone();
                        let mut cfg = old_cfg.clone();
                        match id {
                            ControlId::SliderCps => {
                                cfg.cps = (cfg.cps as i32 + dir).clamp(1, 50) as u32;
                            }
                            ControlId::SliderCpsMin => {
                                cfg.cps_min = (cfg.cps_min as i32 + dir).clamp(1, 50) as u32;
                                if cfg.cps_min > cfg.cps_max {
                                    cfg.cps_max = cfg.cps_min;
                                }
                            }
                            ControlId::SliderCpsMax => {
                                cfg.cps_max = (cfg.cps_max as i32 + dir).clamp(1, 50) as u32;
                                if cfg.cps_max < cfg.cps_min {
                                    cfg.cps_min = cfg.cps_max;
                                }
                            }
                            ControlId::SliderOpacity => {
                                let pct =
                                    ((cfg.overlay_opacity * 100.0).round() as i32 + dir * 5)
                                        .clamp(25, 100);
                                cfg.overlay_opacity = pct as f32 / 100.0;
                            }
                            id if id.is_numeric() => {
                                let step = match id {
                                    ControlId::NumStopClicks => 10,
                                    ControlId::NumFixedX | ControlId::NumFixedY => 5,
                                    _ => 1,
                                };
                                let cur = st.get_numeric_val(&cfg, id);
                                st.set_numeric_val(&mut cfg, id, cur + dir * step);
                            }
                            _ => return,
                        }
                        st.apply_config_change(hwnd, &old_cfg, cfg);
                        need_repaint = true;
                    }
                }
            });
            if need_repaint {
                invalidate(hwnd);
            }
            return 0;
        }
        WM_KEYDOWN => {
            let mut handled = false;
            UI_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if st.focused_num.is_some() {
                        match wparam {
                            VK_RETURN => {
                                st.commit_focused_num(hwnd);
                                handled = true;
                            }
                            VK_ESCAPE => {
                                st.focused_num = None;
                                handled = true;
                            }
                            VK_BACK => {
                                if let Some((_, ref mut buf)) = st.focused_num {
                                    buf.pop();
                                }
                                handled = true;
                            }
                            _ => {}
                        }
                    } else if wparam == VK_ESCAPE && st.dropdown_open {
                        st.dropdown_open = false;
                        handled = true;
                    }
                }
            });
            if handled {
                invalidate(hwnd);
                return 0;
            }
        }
        WM_CHAR => {
            let mut handled = false;
            UI_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if let Some((fid, ref mut buf)) = st.focused_num {
                        if let Some(ch) = char::from_u32(wparam as u32) {
                            let allow_minus =
                                matches!(fid, ControlId::NumFixedX | ControlId::NumFixedY)
                                    && buf.is_empty();
                            if (ch.is_ascii_digit() || (ch == '-' && allow_minus)) && buf.len() < 7
                            {
                                buf.push(ch);
                                handled = true;
                            }
                        }
                    }
                }
            });
            if handled {
                invalidate(hwnd);
                return 0;
            }
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) as isize == HTCLIENT {
                let cursor_id = UI_STATE.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .and_then(|st| {
                            if st.active_slider.is_some() || st.drag_num.is_some() {
                                return Some(IDC_SIZEWE);
                            }
                            st.hovered.map(|id| {
                                if id.is_slider() || id.is_numeric() {
                                    IDC_SIZEWE
                                } else {
                                    IDC_HAND
                                }
                            })
                        })
                        .unwrap_or(IDC_ARROW)
                });
                SetCursor(LoadCursorW(null_mut(), cursor_id));
                return 1;
            }
        }
        WM_CLOSE => {
            let should_hide = UI_STATE.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|st| {
                        let hide = st.shared.config.lock().unwrap().close_to_tray;
                        if !hide {
                            st.tray.remove();
                        }
                        hide
                    })
                    .unwrap_or(false)
            });
            if should_hide {
                ShowWindow(hwnd, SW_HIDE);
                trim_working_set();
                return 0;
            }
            tray::hide_main_window();
            PostQuitMessage(0);
            return 0;
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn run_window(
    shared: Arc<SharedState>,
    overlay: OverlayHandle,
    tray: TrayHandle,
    ui_handle: UiHandle,
) {
    unsafe {
        let hinstance = GetModuleHandleW(null());
        let class_name = wide("AutoclickerMainWindowClass");
        let title = wide("Autoclicker");

        let icon_big = LoadImageW(hinstance, 1 as *const u16, IMAGE_ICON, 32, 32, LR_DEFAULTCOLOR);
        let icon_small = LoadImageW(hinstance, 1 as *const u16, IMAGE_ICON, 16, 16, LR_DEFAULTCOLOR);

        let wc = WNDCLASSEXW {
            cb_size: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: main_wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinstance,
            h_icon: icon_big,
            h_cursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbr_background: null_mut(),
            lpsz_menu_name: null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: icon_small,
        };
        RegisterClassExW(&wc);

        let sys_dpi = GetDpiForSystem().max(96);
        let scale = sys_dpi as f32 / 96.0;
        let initial_h = 398.0;
        let client_w = (WINDOW_W * scale).round() as i32;
        let client_h = (initial_h * scale).round() as i32;

        let mut rc = RECT {
            left: 0,
            top: 0,
            right: client_w,
            bottom: client_h,
        };
        AdjustWindowRectExForDpi(&mut rc, WINDOW_STYLE, 0, 0, sys_dpi);
        let win_w = rc.right - rc.left;
        let win_h = rc.bottom - rc.top;
        let pos_x = (GetSystemMetrics(SM_CXSCREEN) - win_w) / 2;
        let pos_y = (GetSystemMetrics(SM_CYSCREEN) - win_h) / 2;

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WINDOW_STYLE | WS_VISIBLE,
            pos_x,
            pos_y,
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            hinstance,
            null_mut(),
        );
        if hwnd.is_null() {
            return;
        }

        let initial_theme = shared.config.lock().unwrap().theme;
        apply_window_theme(hwnd, initial_theme);

        if !icon_big.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG, icon_big as isize);
        }
        if !icon_small.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL, icon_small as isize);
        }

        let actual_dpi = GetDpiForWindow(hwnd).max(96);
        let actual_scale = actual_dpi as f32 / 96.0;
        let actual_w = (WINDOW_W * actual_scale).round() as u32;
        let actual_h = (initial_h * actual_scale).round() as u32;

        ui_handle.set_hwnd(hwnd);

        UI_STATE.with(|cell| {
            *cell.borrow_mut() = Some(WindowState {
                shared,
                overlay,
                tray,
                ui_handle,
                fonts: Fonts::load(),
                canvas: Canvas::new(actual_w, actual_h, actual_scale),
                bgra_buf: Vec::new(),
                scale: actual_scale,
                dpi: actual_dpi,
                logical_h: 0.0,
                tab: ActiveTab::Main,
                hovered: None,
                tracking_mouse: false,
                dropdown_open: false,
                active_slider: None,
                drag_num: None,
                focused_num: None,
                hitboxes: Vec::with_capacity(32),
                popup_hitboxes: Vec::with_capacity(8),
            });
        });

        ShowWindow(hwnd, SW_SHOW);
        invalidate(hwnd);

        let mut msg = MSG {
            hwnd: null_mut(),
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            pt: POINT { x: 0, y: 0 },
        };
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
