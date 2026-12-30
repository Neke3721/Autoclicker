mod tab_clicker;
mod tab_options;
mod target;
mod theme;
mod widgets;

use crate::config::{
    AppConfig, AutoStopMode, ClickButton, ClickPositionMode, ClickType, Language, OverlayPosition,
    Theme, TriggerMode,
};
use crate::engine::SharedState;
use crate::gfx::{Canvas, Fonts, Rect};
use crate::overlay::OverlayHandle;
use crate::tray::{self, TrayHandle};
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;
use target::TargetState;
use theme::{apply_window_theme, palette, rgba, tr, RGB_ACCENT, RGB_MUTED, RGB_TEXT};

pub(super) const WINDOW_W: f32 = 392.0;
pub(super) const TARGET_PANEL_W: f32 = 248.0;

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
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_MBUTTONDOWN: u32 = 0x0207;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_APP_REPAINT: u32 = 0x8020;
const TARGET_TIMER_ID: usize = 2;

const TME_LEAVE: u32 = 0x0000_0002;
const HTCLIENT: isize = 1;
const ICON_SMALL: usize = 0;
const ICON_BIG: usize = 1;
const IMAGE_ICON: u32 = 1;
const LR_DEFAULTCOLOR: u32 = 0x0000;
const IDC_ARROW: *const u16 = 32512 as *const u16;
const IDC_CROSS: *const u16 = 32515 as *const u16;
const IDC_HAND: *const u16 = 32649 as *const u16;
const IDC_SIZEWE: *const u16 = 32644 as *const u16;

const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;
const SRCCOPY: u32 = 0x00CC_0020;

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
    fn SetTimer(
        hwnd: *mut c_void,
        n_id_event: usize,
        u_elapse: u32,
        lp_timer_func: *const c_void,
    ) -> usize;
    fn KillTimer(hwnd: *mut c_void, u_id_event: usize) -> i32;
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
pub(super) enum ControlId {
    TargetToggleBtn,
    TargetArea,
    TargetResetBtn,
    ThemeOled,
    ThemeDark,
    LangEn,
    LangPl,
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

pub(super) struct WindowState {
    pub shared: Arc<SharedState>,
    overlay: OverlayHandle,
    tray: TrayHandle,
    ui_handle: UiHandle,
    pub fonts: Fonts,
    pub canvas: Canvas,
    bgra_buf: Vec<u8>,
    scale: f32,
    dpi: u32,
    logical_w: f32,
    pub logical_h: f32,
    tab: ActiveTab,
    target: TargetState,
    pub hovered: Option<ControlId>,
    tracking_mouse: bool,
    pub dropdown_open: bool,
    pub active_slider: Option<(ControlId, Rect)>,
    drag_num: Option<(ControlId, f32, i32, bool)>,
    pub focused_num: Option<(ControlId, String)>,
    pub hitboxes: Vec<(ControlId, Rect)>,
    pub popup_hitboxes: Vec<(ControlId, Rect)>,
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
            106.0
        } else {
            72.0
        };
        let stop_h: f32 = if cfg.auto_stop_mode != AutoStopMode::None {
            104.0
        } else {
            72.0
        };
        let ov_h: f32 = if cfg.overlay_enabled { 134.0 } else { 102.0 };
        let app_h: f32 = 106.0;
        let options_body = pos_h + 8.0 + stop_h + 8.0 + ov_h + 8.0 + app_h;

        (header_and_tabs + main_body.max(options_body) + footer).ceil()
    }

    fn ensure_window_size(&mut self, hwnd: *mut c_void, desired_w: f32, desired_h: f32) {
        if (desired_w - self.logical_w).abs() < 1.0 && (desired_h - self.logical_h).abs() < 1.0 {
            return;
        }
        self.logical_w = desired_w;
        self.logical_h = desired_h;
        let client_w = (desired_w * self.scale).round() as i32;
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

    fn record_target_hit(&mut self, hwnd: *mut c_void, mx: f32, my: f32) -> bool {
        if !self.target.try_hit(mx, my) {
            return false;
        }
        if !self.target.timer_active {
            unsafe {
                SetTimer(hwnd, TARGET_TIMER_ID, 50, null());
            }
            self.target.timer_active = true;
        }
        true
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

        let desired_w = if self.target.open {
            WINDOW_W + TARGET_PANEL_W
        } else {
            WINDOW_W
        };
        let desired_h = self.compute_content_height(&cfg, recording_hint.is_some());
        self.ensure_window_size(hwnd, desired_w, desired_h);

        let p = palette(cfg.theme);
        self.hitboxes.clear();
        self.popup_hitboxes.clear();
        self.canvas.clear(p.bg);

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
            (p.pill_active_bg, p.pill_active_bd, p.accent, RGB_ACCENT)
        } else {
            (p.card, p.border, rgba(142, 149, 162, 255), RGB_MUTED)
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
            if tray_hov { p.hover } else { p.card },
            1.0,
            if tray_hov { p.sel_border } else { p.border },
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

        let tgt_btn_r = Rect::new(tray_r.x - 6.0 - 28.0, y + 1.0, 28.0, 28.0);
        let tgt_hov = self.hovered == Some(ControlId::TargetToggleBtn);
        self.canvas.rounded_box(
            tgt_btn_r,
            6.0,
            if self.target.open {
                p.selected
            } else if tgt_hov {
                p.hover
            } else {
                p.card
            },
            1.0,
            if self.target.open || tgt_hov {
                p.sel_border
            } else {
                p.border
            },
        );
        let icon_col = if self.target.open || tgt_hov {
            rgba(232, 236, 242, 255)
        } else {
            rgba(155, 162, 175, 255)
        };
        self.canvas
            .stroke_circle(tgt_btn_r.cx(), tgt_btn_r.cy(), 8.0, 1.3, icon_col);
        self.canvas
            .stroke_circle(tgt_btn_r.cx(), tgt_btn_r.cy(), 4.6, 1.2, icon_col);
        self.canvas
            .fill_circle(tgt_btn_r.cx(), tgt_btn_r.cy(), 1.8, icon_col);
        self.hitboxes.push((ControlId::TargetToggleBtn, tgt_btn_r));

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

        let overlay_dropdown_anchor = match self.tab {
            ActiveTab::Main => {
                self.render_clicker_tab(&cfg, is_recording, recording_hint, pad, full_w, y, p, &s);
                None
            }
            ActiveTab::Options => {
                self.render_options_tab(&cfg, is_picking, pad, full_w, y, p, &s)
            }
        };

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

        if self.target.open {
            self.render_target_panel(pad, p, &s);
        }

        if self.dropdown_open {
            if let Some(anchor) = overlay_dropdown_anchor {
                self.render_overlay_dropdown(&cfg, anchor, p);
            } else {
                self.dropdown_open = false;
            }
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
            ControlId::TargetToggleBtn => {
                self.target.open = !self.target.open;
                return;
            }
            ControlId::TargetResetBtn => {
                self.target.reset();
                return;
            }
            ControlId::TargetArea => {
                return;
            }
            ControlId::ThemeOled => cfg.theme = Theme::Oled,
            ControlId::ThemeDark => cfg.theme = Theme::Dark,
            ControlId::LangEn => cfg.language = Language::En,
            ControlId::LangPl => cfg.language = Language::Pl,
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
                    if st.record_target_hit(hwnd, mx, my) {
                        st.dropdown_open = false;
                        st.commit_focused_num(hwnd);
                        return;
                    }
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
        WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            let mut hit = false;
            UI_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    let (mx, my) = lparam_xy(lparam, st.scale);
                    hit = st.record_target_hit(hwnd, mx, my);
                }
            });
            if hit {
                invalidate(hwnd);
                return 0;
            }
        }
        WM_TIMER if wparam == TARGET_TIMER_ID => {
            let mut need_repaint = false;
            UI_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    let had_activity = st.target.is_active();
                    st.target.prune(Instant::now());
                    need_repaint = had_activity;
                    if !st.target.is_active() && st.target.timer_active {
                        KillTimer(hwnd, TARGET_TIMER_ID);
                        st.target.timer_active = false;
                    }
                }
            });
            if need_repaint {
                invalidate(hwnd);
            }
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
                                if id == ControlId::TargetArea {
                                    IDC_CROSS
                                } else if id.is_slider() || id.is_numeric() {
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
        let initial_h = 540.0;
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
                logical_w: 0.0,
                logical_h: 0.0,
                tab: ActiveTab::Main,
                target: TargetState::new(),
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
