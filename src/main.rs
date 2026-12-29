#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod overlay;
mod tray;

use config::{
    AppConfig, AutoStopMode, ClickButton, ClickPositionMode, ClickType, Hotkey, Language,
    OverlayPosition, Trigger, TriggerMode, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2,
};
use eframe::egui;
use overlay::OverlayHandle;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tray::TrayHandle;

const INPUT_MOUSE: u32 = 0;
const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;

const VK_LBUTTON: i32 = 0x01;
const VK_RETURN: i32 = 0x0D;
const VK_SHIFT: u32 = 0x10;
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_ESCAPE: u32 = 0x1B;
const VK_SPACE: i32 = 0x20;
const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;
const VK_F7: u32 = 0x76;
const VK_LSHIFT: i32 = 0xA0;
const VK_RSHIFT: i32 = 0xA1;
const VK_LCONTROL: i32 = 0xA2;
const VK_RCONTROL: i32 = 0xA3;
const VK_LMENU: i32 = 0xA4;
const VK_RMENU: i32 = 0xA5;

const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_NOREPEAT: u32 = 0x4000;
const WM_HOTKEY: u32 = 0x0312;
const PM_REMOVE: u32 = 0x0001;
const HOTKEY_ID: i32 = 1;

const WINDOW_W: f32 = 360.0;

#[repr(C)]
#[derive(Clone, Copy)]
struct POINT {
    x: i32,
    y: i32,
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
#[derive(Clone, Copy)]
struct MOUSEINPUT {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
struct INPUT {
    type_: u32,
    mi: MOUSEINPUT,
}

#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(v_key: i32) -> i16;
    fn SendInput(c_inputs: u32, p_inputs: *const INPUT, cb_size: i32) -> u32;
    fn GetCursorPos(lp_point: *mut POINT) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn RegisterHotKey(h_wnd: *mut c_void, id: i32, fs_modifiers: u32, vk: u32) -> i32;
    fn UnregisterHotKey(h_wnd: *mut c_void, id: i32) -> i32;
    fn PeekMessageW(
        lp_msg: *mut MSG,
        h_wnd: *mut c_void,
        w_msg_filter_min: u32,
        w_msg_filter_max: u32,
        w_remove_msg: u32,
    ) -> i32;
}

fn is_vk_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

fn is_trigger_down(trigger: Trigger) -> bool {
    is_vk_down(trigger.vk_code() as i32)
}

fn get_cursor_pos() -> (i32, i32) {
    let mut pt = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut pt);
    }
    (pt.x, pt.y)
}

fn current_modifiers() -> (bool, bool, bool) {
    let ralt = is_vk_down(VK_RMENU);
    let lalt = is_vk_down(VK_LMENU);
    let rctrl = is_vk_down(VK_RCONTROL);
    let lctrl = is_vk_down(VK_LCONTROL);
    let shift = is_vk_down(VK_LSHIFT) || is_vk_down(VK_RSHIFT);

    let alt = lalt || ralt;
    let ctrl = rctrl || (lctrl && !ralt);
    (ctrl, alt, shift)
}

fn send_mouse_flag(dw_flags: u32) {
    let input = INPUT {
        type_: INPUT_MOUSE,
        mi: MOUSEINPUT {
            dx: 0,
            dy: 0,
            mouse_data: 0,
            dw_flags,
            time: 0,
            dw_extra_info: 0,
        },
    };
    unsafe {
        SendInput(1, &input, size_of::<INPUT>() as i32);
    }
}

fn mouse_flags(button: ClickButton) -> (u32, u32) {
    match button {
        ClickButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        ClickButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        ClickButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
    }
}

struct FastRng(u64);

impl FastRng {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self(nanos ^ 0xA076_1D64_78BD_642F | 1)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64)
    }

    fn range_u64(&mut self, min: u64, max: u64) -> u64 {
        if min >= max {
            return min;
        }
        min + (self.next_u64() % (max - min + 1))
    }

    fn range_f64(&mut self, min: f64, max: f64) -> f64 {
        if min >= max {
            return min;
        }
        min + self.next_f64() * (max - min)
    }
}

fn is_bindable_vk(vk: u32) -> bool {
    match vk {
        VK_RBUTTON | VK_MBUTTON | VK_XBUTTON1 | VK_XBUTTON2 => true,
        VK_SHIFT
        | VK_CONTROL
        | VK_MENU
        | VK_LWIN
        | VK_RWIN
        | 0xA0
        | 0xA1
        | 0xA2
        | 0xA3
        | 0xA4
        | 0xA5 => false,
        0x08 | 0x09 | 0x0D | 0x13 | 0x14 | 0x1B | 0x20..=0x2E | 0x30..=0x39 | 0x41..=0x5A
        | 0x60..=0x87 | 0x90 | 0x91 | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2 => true,
        _ => false,
    }
}

#[derive(Clone, Copy)]
enum RecordingHint {
    F7Reserved,
}

struct SharedState {
    clicking: AtomicBool,
    simulating_click: AtomicBool,
    recording_hotkey: AtomicBool,
    picking_point: AtomicBool,
    config: Mutex<AppConfig>,
    recording_hint: Mutex<Option<RecordingHint>>,
    session_clicks: AtomicU64,
    session_start: Mutex<Option<Instant>>,
}

impl SharedState {
    fn set_clicking(&self, active: bool, overlay: &OverlayHandle, egui_ctx: &egui::Context) {
        let prev = self.clicking.swap(active, Ordering::AcqRel);
        if active && !prev {
            self.session_clicks.store(0, Ordering::Release);
            *self.session_start.lock().unwrap() = Some(Instant::now());
        } else if !active {
            *self.session_start.lock().unwrap() = None;
        }
        let show_overlay = active && self.config.lock().unwrap().overlay_enabled;
        overlay.set_visible(show_overlay);
        egui_ctx.request_repaint();
    }

    fn toggle_clicking(&self, overlay: &OverlayHandle, egui_ctx: &egui::Context) {
        let next = !self.clicking.load(Ordering::Acquire);
        self.set_clicking(next, overlay, egui_ctx);
    }
}

fn snapshot_all_keys() -> [bool; 256] {
    let mut state = [false; 256];
    for vk in 1..255u32 {
        if is_bindable_vk(vk) {
            state[vk as usize] = is_vk_down(vk as i32);
        }
    }
    state
}

fn register_system_hotkey(hotkey: Hotkey) -> bool {
    let Trigger::Key(vk) = hotkey.trigger else {
        return false;
    };
    let mut mods = MOD_NOREPEAT;
    if hotkey.ctrl {
        mods |= MOD_CONTROL;
    }
    if hotkey.alt {
        mods |= MOD_ALT;
    }
    if hotkey.shift {
        mods |= MOD_SHIFT;
    }
    unsafe { RegisterHotKey(null_mut(), HOTKEY_ID, mods, vk) != 0 }
}

fn unregister_system_hotkey() {
    unsafe {
        UnregisterHotKey(null_mut(), HOTKEY_ID);
    }
}

fn interruptible_sleep(shared: &SharedState, duration: Duration) {
    let deadline = Instant::now() + duration;
    loop {
        if !shared.clicking.load(Ordering::Acquire) {
            break;
        }
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let remaining = deadline - now;
        thread::sleep(remaining.min(Duration::from_millis(8)));
    }
}

fn perform_single_click(shared: &SharedState, button: ClickButton, hold_us: u64) {
    let (down_flag, up_flag) = mouse_flags(button);
    shared.simulating_click.store(true, Ordering::Release);
    send_mouse_flag(down_flag);
    if hold_us > 0 {
        thread::sleep(Duration::from_micros(hold_us));
    }
    send_mouse_flag(up_flag);
    shared.simulating_click.store(false, Ordering::Release);
}

fn run_clicker_worker(shared: Arc<SharedState>, overlay: OverlayHandle, egui_ctx: egui::Context) {
    let mut rng = FastRng::new();

    loop {
        if !shared.clicking.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(12));
            continue;
        }

        let cfg = shared.config.lock().unwrap().clone();

        if cfg.auto_stop_mode == AutoStopMode::Seconds {
            let elapsed_s = shared
                .session_start
                .lock()
                .unwrap()
                .map(|t| t.elapsed().as_secs_f64())
                .unwrap_or(0.0);
            if elapsed_s >= cfg.auto_stop_seconds as f64 {
                shared.set_clicking(false, &overlay, &egui_ctx);
                continue;
            }
        }

        let cycle_start = Instant::now();

        let cps = if cfg.random_cps {
            rng.range_f64(cfg.cps_min.max(1) as f64, cfg.cps_max.max(cfg.cps_min) as f64)
        } else {
            cfg.cps.max(1) as f64
        };
        let interval_us = (1_000_000.0 / cps).round().max(1000.0) as u64;

        let hold_us = if cfg.real_hold_duration {
            let raw_us = rng.range_u64(
                cfg.hold_min_ms as u64 * 1000,
                cfg.hold_max_ms.max(cfg.hold_min_ms) as u64 * 1000,
            );
            let max_cap = match cfg.click_type {
                ClickType::Single => interval_us * 40 / 100,
                ClickType::Double => interval_us * 18 / 100,
            };
            raw_us.min(max_cap)
        } else {
            0
        };

        if cfg.position_mode == ClickPositionMode::Fixed {
            unsafe {
                SetCursorPos(cfg.fixed_x, cfg.fixed_y);
            }
        }

        perform_single_click(&shared, cfg.click_button, hold_us);

        if cfg.click_type == ClickType::Double && shared.clicking.load(Ordering::Acquire) {
            let gap_us = rng.range_u64(22_000, 38_000).min(interval_us / 4);
            thread::sleep(Duration::from_micros(gap_us));
            if shared.clicking.load(Ordering::Acquire) {
                if cfg.position_mode == ClickPositionMode::Fixed {
                    unsafe {
                        SetCursorPos(cfg.fixed_x, cfg.fixed_y);
                    }
                }
                perform_single_click(&shared, cfg.click_button, hold_us);
            }
        }

        let total_clicks = shared.session_clicks.fetch_add(1, Ordering::AcqRel) + 1;

        if cfg.auto_stop_mode == AutoStopMode::Clicks && total_clicks >= cfg.auto_stop_clicks as u64
        {
            shared.set_clicking(false, &overlay, &egui_ctx);
            continue;
        }

        if cfg.auto_stop_mode != AutoStopMode::None {
            egui_ctx.request_repaint();
        }

        let elapsed = cycle_start.elapsed();
        let target = Duration::from_micros(interval_us);
        if let Some(remaining) = target.checked_sub(elapsed) {
            interruptible_sleep(&shared, remaining);
        }
    }
}

fn run_input_listener(
    shared: Arc<SharedState>,
    overlay: OverlayHandle,
    tray: TrayHandle,
    egui_ctx: egui::Context,
) {
    let mut was_recording = false;
    let mut rec_prev_down = [false; 256];
    let mut rec_prev_mods = (false, false, false);

    let mut was_picking = false;
    let mut pick_prev_lmb = false;
    let mut pick_prev_space = false;
    let mut pick_prev_enter = false;
    let mut pick_prev_esc = false;

    let mut registered_hotkey: Option<Hotkey> = None;
    let mut prev_trigger_down = is_trigger_down(shared.config.lock().unwrap().hotkey.trigger);
    let mut hold_locked_until_release = false;
    let mut prev_f7_down = is_vk_down(VK_F7 as i32);

    loop {
        if shared.picking_point.load(Ordering::Acquire) {
            if !was_picking {
                was_picking = true;
                pick_prev_lmb = is_vk_down(VK_LBUTTON);
                pick_prev_space = is_vk_down(VK_SPACE);
                pick_prev_enter = is_vk_down(VK_RETURN);
                pick_prev_esc = is_vk_down(VK_ESCAPE as i32);
            }

            let lmb = is_vk_down(VK_LBUTTON);
            let space = is_vk_down(VK_SPACE);
            let enter = is_vk_down(VK_RETURN);
            let esc = is_vk_down(VK_ESCAPE as i32);

            if esc && !pick_prev_esc {
                shared.picking_point.store(false, Ordering::Release);
                was_picking = false;
                egui_ctx.request_repaint();
            } else if (lmb && !pick_prev_lmb)
                || (space && !pick_prev_space)
                || (enter && !pick_prev_enter)
            {
                let (x, y) = get_cursor_pos();
                {
                    let mut cfg = shared.config.lock().unwrap();
                    cfg.fixed_x = x;
                    cfg.fixed_y = y;
                    cfg.position_mode = ClickPositionMode::Fixed;
                    cfg.save();
                }
                shared.picking_point.store(false, Ordering::Release);
                was_picking = false;
                egui_ctx.request_repaint();
            }

            pick_prev_lmb = lmb;
            pick_prev_space = space;
            pick_prev_enter = enter;
            pick_prev_esc = esc;

            thread::sleep(Duration::from_millis(8));
            continue;
        } else if was_picking {
            was_picking = false;
        }

        let is_recording = shared.recording_hotkey.load(Ordering::Acquire);
        if is_recording {
            if !was_recording {
                if registered_hotkey.take().is_some() {
                    unregister_system_hotkey();
                }
                rec_prev_down = snapshot_all_keys();
                rec_prev_mods = current_modifiers();
                was_recording = true;
            }

            let mods = current_modifiers();
            if mods != rec_prev_mods {
                rec_prev_mods = mods;
                egui_ctx.request_repaint();
            }

            let (ctrl, alt, shift) = mods;
            let mut recorded = false;

            for vk in 1..255u32 {
                if !is_bindable_vk(vk) {
                    continue;
                }
                let down = is_vk_down(vk as i32);
                let prev = rec_prev_down[vk as usize];
                rec_prev_down[vk as usize] = down;

                if down && !prev && !recorded {
                    if vk == VK_ESCAPE && !ctrl && !alt && !shift {
                        shared.recording_hotkey.store(false, Ordering::Release);
                        *shared.recording_hint.lock().unwrap() = None;
                        egui_ctx.request_repaint();
                        recorded = true;
                    } else if vk == VK_F7 && !ctrl && !alt && !shift {
                        *shared.recording_hint.lock().unwrap() = Some(RecordingHint::F7Reserved);
                        egui_ctx.request_repaint();
                    } else {
                        let trigger = Trigger::from_vk(vk);
                        {
                            let mut cfg = shared.config.lock().unwrap();
                            cfg.hotkey = Hotkey {
                                ctrl,
                                alt,
                                shift,
                                trigger,
                            };
                            cfg.save();
                        }
                        *shared.recording_hint.lock().unwrap() = None;
                        shared.recording_hotkey.store(false, Ordering::Release);

                        prev_trigger_down = true;
                        hold_locked_until_release = true;
                        prev_f7_down = is_vk_down(VK_F7 as i32);
                        egui_ctx.request_repaint();
                        recorded = true;
                    }
                }
            }

            if recorded {
                was_recording = false;
            }

            thread::sleep(Duration::from_millis(5));
            continue;
        }

        if was_recording {
            was_recording = false;
            let hk = shared.config.lock().unwrap().hotkey;
            prev_trigger_down = is_trigger_down(hk.trigger);
            prev_f7_down = is_vk_down(VK_F7 as i32);
        }

        let f7_down = is_vk_down(VK_F7 as i32);
        if f7_down && !prev_f7_down {
            let (ctrl, alt, shift) = current_modifiers();
            if !ctrl && !alt && !shift {
                tray.remove();
                thread::sleep(Duration::from_millis(30));
                std::process::exit(0);
            }
        }
        prev_f7_down = f7_down;

        let (hotkey, trigger_mode, click_button) = {
            let cfg = shared.config.lock().unwrap();
            (cfg.hotkey, cfg.trigger_mode, cfg.click_button)
        };

        if registered_hotkey != Some(hotkey) {
            if registered_hotkey.take().is_some() {
                unregister_system_hotkey();
            }
            if !hotkey.trigger.is_mouse() && register_system_hotkey(hotkey) {
                registered_hotkey = Some(hotkey);
            }
            prev_trigger_down = is_trigger_down(hotkey.trigger);
            hold_locked_until_release = false;
        }

        let mut hotkey_fired = false;
        if registered_hotkey.is_some() {
            let mut msg = MSG {
                hwnd: null_mut(),
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt: POINT { x: 0, y: 0 },
            };
            while unsafe { PeekMessageW(&mut msg, null_mut(), WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }
                != 0
            {
                if msg.w_param == HOTKEY_ID as usize {
                    hotkey_fired = true;
                }
            }
        }

        let same_mouse_btn = matches!(
            (hotkey.trigger, click_button),
            (Trigger::MouseRight, ClickButton::Right)
                | (Trigger::MouseMiddle, ClickButton::Middle)
        );
        if same_mouse_btn && shared.simulating_click.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(5));
            continue;
        }

        match trigger_mode {
            TriggerMode::Toggle => {
                hold_locked_until_release = false;
                if registered_hotkey.is_some() {
                    if hotkey_fired {
                        shared.toggle_clicking(&overlay, &egui_ctx);
                    }
                } else {
                    let trigger_down = is_trigger_down(hotkey.trigger);
                    if trigger_down && !prev_trigger_down {
                        let (ctrl, alt, shift) = current_modifiers();
                        if hotkey.matches(ctrl, alt, shift) {
                            shared.toggle_clicking(&overlay, &egui_ctx);
                        }
                    }
                    prev_trigger_down = trigger_down;
                }
            }
            TriggerMode::Hold => {
                let trigger_down = is_trigger_down(hotkey.trigger);
                let (ctrl, alt, shift) = current_modifiers();
                let held_now = trigger_down && hotkey.matches(ctrl, alt, shift);

                if !trigger_down {
                    hold_locked_until_release = false;
                    if shared.clicking.load(Ordering::Acquire) {
                        shared.set_clicking(false, &overlay, &egui_ctx);
                    }
                } else if held_now && !hold_locked_until_release {
                    if !shared.clicking.load(Ordering::Acquire) {
                        if prev_trigger_down && !hotkey_fired {
                            hold_locked_until_release = true;
                        } else {
                            shared.set_clicking(true, &overlay, &egui_ctx);
                        }
                    }
                } else if !held_now && shared.clicking.load(Ordering::Acquire) {
                    shared.set_clicking(false, &overlay, &egui_ctx);
                }

                prev_trigger_down = trigger_down;
            }
        }

        thread::sleep(Duration::from_millis(5));
    }
}

struct Strings {
    status_active: &'static str,
    status_off: &'static str,
    lang_tip: &'static str,
    to_tray: &'static str,
    to_tray_tip: &'static str,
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
            lang_tip: "Language: English (click to switch to Polish)",
            to_tray: "To tray",
            to_tray_tip: "Minimize window to system tray",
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
            lang_tip: "Język: Polski (kliknij, aby przełączyć na angielski)",
            to_tray: "Do tray'a",
            to_tray_tip: "Schowaj okno do ikony obok zegara",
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Main,
    Options,
}

const COL_BG: egui::Color32 = egui::Color32::from_rgb(17, 18, 22);
const COL_CARD: egui::Color32 = egui::Color32::from_rgb(24, 26, 31);
const COL_BORDER: egui::Color32 = egui::Color32::from_rgb(40, 43, 52);
const COL_SURFACE: egui::Color32 = egui::Color32::from_rgb(32, 35, 42);
const COL_SURFACE_HOVER: egui::Color32 = egui::Color32::from_rgb(42, 46, 55);
const COL_TEXT: egui::Color32 = egui::Color32::from_rgb(232, 236, 242);
const COL_MUTED: egui::Color32 = egui::Color32::from_rgb(142, 149, 162);
const COL_ACCENT: egui::Color32 = egui::Color32::from_rgb(46, 204, 113);
const COL_SELECTED: egui::Color32 = egui::Color32::from_rgb(46, 52, 66);
const COL_SELECTED_BORDER: egui::Color32 = egui::Color32::from_rgb(82, 92, 114);
const COL_WARN: egui::Color32 = egui::Color32::from_rgb(245, 198, 92);

fn apply_clean_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = COL_BG;
    visuals.window_fill = COL_CARD;
    visuals.extreme_bg_color = egui::Color32::from_rgb(14, 15, 19);
    visuals.override_text_color = Some(COL_TEXT);

    visuals.widgets.noninteractive.bg_fill = COL_CARD;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, COL_BORDER);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, COL_TEXT);
    visuals.widgets.noninteractive.rounding = egui::Rounding::same(6.0);

    visuals.widgets.inactive.bg_fill = COL_SURFACE;
    visuals.widgets.inactive.weak_bg_fill = COL_SURFACE;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, COL_BORDER);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, COL_TEXT);
    visuals.widgets.inactive.rounding = egui::Rounding::same(6.0);

    visuals.widgets.hovered.bg_fill = COL_SURFACE_HOVER;
    visuals.widgets.hovered.weak_bg_fill = COL_SURFACE_HOVER;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, COL_SELECTED_BORDER);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, COL_TEXT);
    visuals.widgets.hovered.rounding = egui::Rounding::same(6.0);

    visuals.widgets.active.bg_fill = COL_SELECTED;
    visuals.widgets.active.weak_bg_fill = COL_SELECTED;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, COL_SELECTED_BORDER);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, COL_TEXT);
    visuals.widgets.active.rounding = egui::Rounding::same(6.0);

    visuals.selection.bg_fill = COL_SELECTED;
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, COL_SELECTED_BORDER);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.slider_width = 155.0;
    ctx.set_style(style);
}

fn card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(COL_CARD)
        .stroke(egui::Stroke::new(1.0_f32, COL_BORDER))
        .rounding(egui::Rounding::same(9.0))
        .inner_margin(egui::Margin::symmetric(12.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

fn section_title(ui: &mut egui::Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .size(11.0)
            .strong()
            .color(COL_MUTED),
    );
}

fn seg_btn<T: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut T, value: T, label: &str, w: f32) {
    let selected = *current == value;
    let btn = egui::Button::new(egui::RichText::new(label).size(12.5).color(if selected {
        COL_TEXT
    } else {
        COL_MUTED
    }))
    .fill(if selected { COL_SELECTED } else { COL_SURFACE })
    .stroke(egui::Stroke::new(
        1.0_f32,
        if selected {
            COL_SELECTED_BORDER
        } else {
            COL_BORDER
        },
    ))
    .rounding(egui::Rounding::same(6.0));

    if ui.add_sized([w, 25.0], btn).clicked() {
        *current = value;
    }
}

fn paint_flag(painter: &egui::Painter, rect: egui::Rect, lang: Language) {
    let clipped = painter.with_clip_rect(rect);
    match lang {
        Language::Pl => {
            let mid_y = rect.center().y;
            let top = egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, mid_y));
            let bottom = egui::Rect::from_min_max(egui::pos2(rect.min.x, mid_y), rect.max);
            clipped.rect_filled(top, 0.0, egui::Color32::from_rgb(245, 245, 248));
            clipped.rect_filled(bottom, 0.0, egui::Color32::from_rgb(220, 20, 60));
        }
        Language::En => {
            let blue = egui::Color32::from_rgb(1, 33, 105);
            let white = egui::Color32::from_rgb(245, 245, 248);
            let red = egui::Color32::from_rgb(200, 16, 46);
            clipped.rect_filled(rect, 0.0, blue);

            let tl = rect.left_top();
            let tr = rect.right_top();
            let bl = rect.left_bottom();
            let br = rect.right_bottom();
            clipped.line_segment([tl, br], egui::Stroke::new(3.0_f32, white));
            clipped.line_segment([tr, bl], egui::Stroke::new(3.0_f32, white));
            clipped.line_segment([tl, br], egui::Stroke::new(1.3_f32, red));
            clipped.line_segment([tr, bl], egui::Stroke::new(1.3_f32, red));

            let cx = rect.center().x;
            let cy = rect.center().y;
            let w_bar = (rect.height() * 0.34).max(3.6);
            let r_bar = (rect.height() * 0.20).max(2.0);
            clipped.rect_filled(
                egui::Rect::from_center_size(
                    egui::pos2(cx, cy),
                    egui::vec2(rect.width(), w_bar),
                ),
                0.0,
                white,
            );
            clipped.rect_filled(
                egui::Rect::from_center_size(
                    egui::pos2(cx, cy),
                    egui::vec2(w_bar, rect.height()),
                ),
                0.0,
                white,
            );
            clipped.rect_filled(
                egui::Rect::from_center_size(
                    egui::pos2(cx, cy),
                    egui::vec2(rect.width(), r_bar),
                ),
                0.0,
                red,
            );
            clipped.rect_filled(
                egui::Rect::from_center_size(
                    egui::pos2(cx, cy),
                    egui::vec2(r_bar, rect.height()),
                ),
                0.0,
                red,
            );
        }
    }
    painter.rect_stroke(
        rect,
        1.5_f32,
        egui::Stroke::new(0.8_f32, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 120)),
    );
}

fn flag_button(ui: &mut egui::Ui, lang: Language, tip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(34.0, 24.0), egui::Sense::click());
    let bg = if response.hovered() {
        COL_SURFACE_HOVER
    } else {
        COL_CARD
    };
    let stroke = if response.hovered() {
        COL_SELECTED_BORDER
    } else {
        COL_BORDER
    };
    ui.painter()
        .rect(rect, egui::Rounding::same(6.0), bg, egui::Stroke::new(1.0_f32, stroke));
    let flag_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 12.0));
    paint_flag(ui.painter(), flag_rect, lang);
    response.on_hover_text(tip)
}

struct AutoclickerApp {
    shared: Arc<SharedState>,
    overlay: OverlayHandle,
    tray: TrayHandle,
    tab: ActiveTab,
    last_window_h: f32,
}

impl eframe::App for AutoclickerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) {
            let close_to_tray = self.shared.config.lock().unwrap().close_to_tray;
            if close_to_tray {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                tray::hide_main_window();
            } else {
                self.tray.remove();
            }
        }

        let is_clicking = self.shared.clicking.load(Ordering::Acquire);
        let is_recording = self.shared.recording_hotkey.load(Ordering::Acquire);
        let is_picking = self.shared.picking_point.load(Ordering::Acquire);
        let recording_hint = *self.shared.recording_hint.lock().unwrap();

        let original_cfg = self.shared.config.lock().unwrap().clone();
        let mut cfg = original_cfg.clone();
        let s = tr(cfg.language);
        let mut desired_h = self.last_window_h;

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(COL_BG)
                    .inner_margin(egui::Margin::same(12.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (dot_col, status_txt, pill_bg, pill_border) = if is_clicking {
                        (
                            COL_ACCENT,
                            s.status_active,
                            egui::Color32::from_rgba_unmultiplied(46, 204, 113, 24),
                            egui::Color32::from_rgba_unmultiplied(46, 204, 113, 90),
                        )
                    } else {
                        (COL_MUTED, s.status_off, COL_CARD, COL_BORDER)
                    };

                    egui::Frame::none()
                        .fill(pill_bg)
                        .stroke(egui::Stroke::new(1.0_f32, pill_border))
                        .rounding(egui::Rounding::same(12.0))
                        .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(7.0, 7.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(r.center(), 3.5, dot_col);
                                ui.label(
                                    egui::RichText::new(status_txt)
                                        .size(12.0)
                                        .strong()
                                        .color(if is_clicking { COL_ACCENT } else { COL_MUTED }),
                                );
                            });
                        });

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
                                format!("{:.1}s / {}s", elapsed, cfg.auto_stop_seconds)
                            }
                            AutoStopMode::None => String::new(),
                        };
                        ui.label(egui::RichText::new(progress).size(11.5).color(COL_MUTED));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        let tray_btn = egui::Button::new(
                            egui::RichText::new(s.to_tray).size(12.0).color(COL_MUTED),
                        )
                        .fill(COL_CARD)
                        .stroke(egui::Stroke::new(1.0_f32, COL_BORDER))
                        .rounding(egui::Rounding::same(6.0));
                        if ui
                            .add_sized([72.0, 24.0], tray_btn)
                            .on_hover_text(s.to_tray_tip)
                            .clicked()
                        {
                            tray::hide_main_window();
                        }

                        if flag_button(ui, cfg.language, s.lang_tip).clicked() {
                            cfg.language = match cfg.language {
                                Language::En => Language::Pl,
                                Language::Pl => Language::En,
                            };
                        }
                    });
                });

                ui.add_space(4.0);

                let tab_w = (ui.available_width() - 6.0) * 0.5;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    seg_btn(ui, &mut self.tab, ActiveTab::Main, s.tab_clicker, tab_w);
                    seg_btn(ui, &mut self.tab, ActiveTab::Options, s.tab_options, tab_w);
                });

                ui.add_space(4.0);

                match self.tab {
                    ActiveTab::Main => {
                        card(ui, |ui| {
                            ui.horizontal(|ui| {
                                section_title(ui, s.sec_speed);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.checkbox(&mut cfg.random_cps, s.random_range);
                                    },
                                );
                            });

                            if cfg.random_cps {
                                egui::Grid::new("cps_range_grid")
                                    .num_columns(2)
                                    .spacing([10.0, 6.0])
                                    .show(ui, |ui| {
                                        ui.label(egui::RichText::new("Min").color(COL_MUTED));
                                        ui.add(
                                            egui::Slider::new(&mut cfg.cps_min, 1..=50)
                                                .suffix(" CPS"),
                                        );
                                        ui.end_row();

                                        ui.label(egui::RichText::new("Max").color(COL_MUTED));
                                        ui.add(
                                            egui::Slider::new(&mut cfg.cps_max, 1..=50)
                                                .suffix(" CPS"),
                                        );
                                        ui.end_row();
                                    });
                                if cfg.cps_min > cfg.cps_max {
                                    cfg.cps_max = cfg.cps_min;
                                }
                            } else {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(s.speed_label).color(COL_MUTED));
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::Slider::new(&mut cfg.cps, 1..=50).suffix(" CPS"),
                                    );
                                });
                            }

                            ui.horizontal(|ui| {
                                ui.checkbox(&mut cfg.real_hold_duration, s.real_hold);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.add_enabled_ui(cfg.real_hold_duration, |ui| {
                                            ui.add(
                                                egui::DragValue::new(&mut cfg.hold_max_ms)
                                                    .range(1..=150)
                                                    .suffix(" ms"),
                                            );
                                            ui.label(egui::RichText::new("–").color(COL_MUTED));
                                            ui.add(
                                                egui::DragValue::new(&mut cfg.hold_min_ms)
                                                    .range(1..=150)
                                                    .suffix(" ms"),
                                            );
                                        });
                                    },
                                );
                            });
                        });

                        ui.add_space(2.0);

                        let hotkey_label = cfg.hotkey.display(cfg.language);
                        card(ui, |ui| {
                            section_title(ui, s.sec_activation);

                            let field_w = (ui.available_width() - 68.0).max(160.0);
                            let half_w = (field_w - 6.0) * 0.5;

                            egui::Grid::new("trigger_grid")
                                .num_columns(2)
                                .min_col_width(56.0)
                                .spacing([12.0, 8.0])
                                .show(ui, |ui| {
                                    ui.label(egui::RichText::new(s.hotkey_label).color(COL_MUTED));

                                    let btn = if is_recording {
                                        let (ctrl, alt, shift) = current_modifiers();
                                        let mut preview = Vec::new();
                                        if ctrl {
                                            preview.push("Ctrl");
                                        }
                                        if alt {
                                            preview.push("Alt");
                                        }
                                        if shift {
                                            preview.push("Shift");
                                        }
                                        let label = if preview.is_empty() {
                                            s.press_key.to_string()
                                        } else {
                                            format!("{} + ...", preview.join(" + "))
                                        };

                                        egui::Button::new(
                                            egui::RichText::new(label).color(COL_WARN),
                                        )
                                        .fill(COL_SURFACE)
                                        .stroke(egui::Stroke::new(1.0_f32, COL_WARN))
                                    } else {
                                        egui::Button::new(
                                            egui::RichText::new(&hotkey_label).strong(),
                                        )
                                    };

                                    let response = ui.add_sized([field_w, 26.0], btn);
                                    if response.has_focus() {
                                        response.surrender_focus();
                                    }
                                    if response.clicked_by(egui::PointerButton::Primary) {
                                        let next = !is_recording;
                                        if next {
                                            self.shared.set_clicking(false, &self.overlay, ctx);
                                            self.shared
                                                .picking_point
                                                .store(false, Ordering::Release);
                                        }
                                        *self.shared.recording_hint.lock().unwrap() = None;
                                        self.shared
                                            .recording_hotkey
                                            .store(next, Ordering::Release);
                                    }
                                    ui.end_row();

                                    ui.label(egui::RichText::new(s.mode_label).color(COL_MUTED));
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        seg_btn(
                                            ui,
                                            &mut cfg.trigger_mode,
                                            TriggerMode::Toggle,
                                            "Toggle",
                                            half_w,
                                        );
                                        seg_btn(
                                            ui,
                                            &mut cfg.trigger_mode,
                                            TriggerMode::Hold,
                                            "Hold",
                                            half_w,
                                        );
                                    });
                                    ui.end_row();
                                });

                            if let Some(RecordingHint::F7Reserved) = recording_hint {
                                ui.label(
                                    egui::RichText::new(s.f7_reserved)
                                        .size(11.5)
                                        .color(COL_WARN),
                                );
                            }
                        });

                        ui.add_space(2.0);

                        card(ui, |ui| {
                            section_title(ui, s.sec_click);

                            let field_w = (ui.available_width() - 68.0).max(160.0);
                            let third_w = (field_w - 12.0) / 3.0;
                            let half_w = (field_w - 6.0) * 0.5;

                            egui::Grid::new("click_grid")
                                .num_columns(2)
                                .min_col_width(56.0)
                                .spacing([12.0, 8.0])
                                .show(ui, |ui| {
                                    ui.label(egui::RichText::new(s.button_label).color(COL_MUTED));
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        for btn in [
                                            ClickButton::Left,
                                            ClickButton::Right,
                                            ClickButton::Middle,
                                        ] {
                                            seg_btn(
                                                ui,
                                                &mut cfg.click_button,
                                                btn,
                                                btn.label(cfg.language),
                                                third_w,
                                            );
                                        }
                                    });
                                    ui.end_row();

                                    ui.label(egui::RichText::new(s.type_label).color(COL_MUTED));
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        for ct in [ClickType::Single, ClickType::Double] {
                                            seg_btn(
                                                ui,
                                                &mut cfg.click_type,
                                                ct,
                                                ct.label(cfg.language),
                                                half_w,
                                            );
                                        }
                                    });
                                    ui.end_row();
                                });
                        });
                    }

                    ActiveTab::Options => {
                        card(ui, |ui| {
                            section_title(ui, s.sec_position);

                            let half = (ui.available_width() - 6.0) * 0.5;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                seg_btn(
                                    ui,
                                    &mut cfg.position_mode,
                                    ClickPositionMode::Cursor,
                                    s.pos_cursor,
                                    half,
                                );
                                seg_btn(
                                    ui,
                                    &mut cfg.position_mode,
                                    ClickPositionMode::Fixed,
                                    s.pos_fixed,
                                    half,
                                );
                            });

                            if cfg.position_mode == ClickPositionMode::Fixed {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("X").color(COL_MUTED));
                                    ui.add(egui::DragValue::new(&mut cfg.fixed_x).speed(1.0));
                                    ui.add_space(4.0);
                                    ui.label(egui::RichText::new("Y").color(COL_MUTED));
                                    ui.add(egui::DragValue::new(&mut cfg.fixed_y).speed(1.0));

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let pick_text = if is_picking {
                                                s.pick_prompt
                                            } else {
                                                s.pick_point
                                            };
                                            let pick_btn = if is_picking {
                                                egui::Button::new(
                                                    egui::RichText::new(pick_text).color(COL_WARN),
                                                )
                                                .stroke(egui::Stroke::new(1.0_f32, COL_WARN))
                                            } else {
                                                egui::Button::new(pick_text)
                                            };
                                            let resp = ui.add_sized([110.0, 24.0], pick_btn);
                                            if resp.has_focus() {
                                                resp.surrender_focus();
                                            }
                                            if resp.clicked_by(egui::PointerButton::Primary) {
                                                let next = !is_picking;
                                                if next {
                                                    self.shared.set_clicking(
                                                        false,
                                                        &self.overlay,
                                                        ctx,
                                                    );
                                                    self.shared
                                                        .recording_hotkey
                                                        .store(false, Ordering::Release);
                                                }
                                                self.shared
                                                    .picking_point
                                                    .store(next, Ordering::Release);
                                            }
                                        },
                                    );
                                });
                            }
                        });

                        ui.add_space(2.0);

                        card(ui, |ui| {
                            section_title(ui, s.sec_autostop);

                            let third = (ui.available_width() - 12.0) / 3.0;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                seg_btn(
                                    ui,
                                    &mut cfg.auto_stop_mode,
                                    AutoStopMode::None,
                                    s.stop_none,
                                    third,
                                );
                                seg_btn(
                                    ui,
                                    &mut cfg.auto_stop_mode,
                                    AutoStopMode::Clicks,
                                    s.stop_clicks,
                                    third,
                                );
                                seg_btn(
                                    ui,
                                    &mut cfg.auto_stop_mode,
                                    AutoStopMode::Seconds,
                                    s.stop_time,
                                    third,
                                );
                            });

                            match cfg.auto_stop_mode {
                                AutoStopMode::Clicks => {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(s.click_limit).color(COL_MUTED),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.add(
                                                    egui::DragValue::new(&mut cfg.auto_stop_clicks)
                                                        .range(1..=1_000_000)
                                                        .speed(5.0),
                                                );
                                            },
                                        );
                                    });
                                }
                                AutoStopMode::Seconds => {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(s.stop_after).color(COL_MUTED),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.add(
                                                    egui::DragValue::new(
                                                        &mut cfg.auto_stop_seconds,
                                                    )
                                                    .range(1..=86_400)
                                                    .suffix(" s"),
                                                );
                                            },
                                        );
                                    });
                                }
                                AutoStopMode::None => {}
                            }
                        });

                        ui.add_space(2.0);

                        card(ui, |ui| {
                            section_title(ui, s.sec_overlay_tray);

                            ui.horizontal(|ui| {
                                ui.checkbox(&mut cfg.overlay_enabled, s.show_overlay);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.add_enabled_ui(cfg.overlay_enabled, |ui| {
                                            egui::ComboBox::from_id_salt("overlay_pos")
                                                .selected_text(
                                                    cfg.overlay_position.label(cfg.language),
                                                )
                                                .width(120.0)
                                                .show_ui(ui, |ui| {
                                                    for pos in OverlayPosition::ALL {
                                                        ui.selectable_value(
                                                            &mut cfg.overlay_position,
                                                            pos,
                                                            pos.label(cfg.language),
                                                        );
                                                    }
                                                });
                                        });
                                    },
                                );
                            });

                            if cfg.overlay_enabled {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(s.opacity).color(COL_MUTED));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.spacing_mut().slider_width = 118.0;
                                            let mut pct =
                                                (cfg.overlay_opacity * 100.0).round() as u32;
                                            if ui
                                                .add(
                                                    egui::Slider::new(&mut pct, 25..=100)
                                                        .suffix("%"),
                                                )
                                                .changed()
                                            {
                                                cfg.overlay_opacity =
                                                    (pct as f32 / 100.0).clamp(0.25, 1.0);
                                            }
                                        },
                                    );
                                });
                            }

                            ui.checkbox(&mut cfg.close_to_tray, s.close_to_tray);
                        });
                    }
                }

                ui.add_space(6.0);
                ui.vertical_centered(|ui| {
                    let hotkey_label = cfg.hotkey.display(cfg.language);
                    let mode_txt = match cfg.trigger_mode {
                        TriggerMode::Toggle => s.footer_toggle,
                        TriggerMode::Hold => s.footer_hold,
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "[{}] {}   •   [F7] {}",
                            hotkey_label, mode_txt, s.footer_exit
                        ))
                        .size(11.0)
                        .color(COL_MUTED),
                    );
                });

                desired_h = (ui.min_rect().bottom() + 12.0).ceil().max(300.0);
            });

        if (desired_h - self.last_window_h).abs() >= 1.0 {
            self.last_window_h = desired_h;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                WINDOW_W, desired_h,
            )));
        }

        cfg.sanitize();
        if cfg != original_cfg {
            if cfg.language != original_cfg.language {
                self.tray.set_language(cfg.language);
                self.overlay.set_language(cfg.language);
            }
            if cfg.overlay_position != original_cfg.overlay_position {
                self.overlay.set_position(cfg.overlay_position);
            }
            if (cfg.overlay_opacity - original_cfg.overlay_opacity).abs() > 0.001 {
                self.overlay.set_opacity(cfg.overlay_opacity);
            }
            if cfg.overlay_enabled != original_cfg.overlay_enabled {
                self.overlay
                    .set_visible(is_clicking && cfg.overlay_enabled);
            }
            *self.shared.config.lock().unwrap() = cfg.clone();
            cfg.save();
        }
    }
}

fn main() -> eframe::Result {
    let initial_cfg = AppConfig::load();
    let initial_lang = initial_cfg.language;
    let overlay = OverlayHandle::spawn(
        initial_cfg.overlay_position,
        initial_cfg.overlay_opacity,
        initial_lang,
    );

    let shared = Arc::new(SharedState {
        clicking: AtomicBool::new(false),
        simulating_click: AtomicBool::new(false),
        recording_hotkey: AtomicBool::new(false),
        picking_point: AtomicBool::new(false),
        config: Mutex::new(initial_cfg),
        recording_hint: Mutex::new(None),
        session_clicks: AtomicU64::new(0),
        session_start: Mutex::new(None),
    });

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../icon.png"))
        .expect("Failed to load icon.png");

    let initial_h = 410.0;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([WINDOW_W, initial_h])
            .with_resizable(false)
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "Autoclicker",
        options,
        Box::new(move |cc| {
            apply_clean_theme(&cc.egui_ctx);

            let tray_shared = Arc::clone(&shared);
            let tray_overlay = overlay.clone();
            let tray_ctx = cc.egui_ctx.clone();
            let tray_exit_overlay = overlay.clone();
            let tray = TrayHandle::spawn(
                initial_lang,
                move || {
                    tray_shared.toggle_clicking(&tray_overlay, &tray_ctx);
                },
                move || {
                    tray_exit_overlay.set_visible(false);
                },
            );

            let worker_state = Arc::clone(&shared);
            let worker_overlay = overlay.clone();
            let worker_ctx = cc.egui_ctx.clone();
            thread::spawn(move || run_clicker_worker(worker_state, worker_overlay, worker_ctx));

            let listener_state = Arc::clone(&shared);
            let listener_overlay = overlay.clone();
            let listener_tray = tray.clone();
            let listener_ctx = cc.egui_ctx.clone();
            thread::spawn(move || {
                run_input_listener(listener_state, listener_overlay, listener_tray, listener_ctx)
            });

            Ok(Box::new(AutoclickerApp {
                shared,
                overlay,
                tray,
                tab: ActiveTab::Main,
                last_window_h: initial_h,
            }))
        }),
    )
}
