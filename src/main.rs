#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod gfx;
mod overlay;
mod tray;
mod ui;

use config::{
    AppConfig, AutoStopMode, ClickButton, ClickPositionMode, ClickType, Hotkey, Trigger,
    TriggerMode, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2,
};
use overlay::OverlayHandle;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tray::TrayHandle;
use ui::UiHandle;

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

const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
const ERROR_ALREADY_EXISTS: u32 = 183;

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

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *const c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> *mut c_void;
    fn GetLastError() -> u32;
}

#[link(name = "user32")]
extern "system" {
    fn SetProcessDpiAwarenessContext(value: isize) -> i32;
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

pub(crate) fn current_modifiers() -> (bool, bool, bool) {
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
pub(crate) enum RecordingHint {
    F7Reserved,
}

pub(crate) struct SharedState {
    pub clicking: AtomicBool,
    pub simulating_click: AtomicBool,
    pub recording_hotkey: AtomicBool,
    pub picking_point: AtomicBool,
    pub config: Mutex<AppConfig>,
    pub recording_hint: Mutex<Option<RecordingHint>>,
    pub session_clicks: AtomicU64,
    pub session_start: Mutex<Option<Instant>>,
}

impl SharedState {
    pub fn set_clicking(&self, active: bool, overlay: &OverlayHandle, ui: &UiHandle) {
        let prev = self.clicking.swap(active, Ordering::AcqRel);
        if active && !prev {
            self.session_clicks.store(0, Ordering::Release);
            *self.session_start.lock().unwrap() = Some(Instant::now());
        } else if !active {
            *self.session_start.lock().unwrap() = None;
        }
        let show_overlay = active && self.config.lock().unwrap().overlay_enabled;
        overlay.set_visible(show_overlay);
        ui.request_repaint();
    }

    pub fn toggle_clicking(&self, overlay: &OverlayHandle, ui: &UiHandle) {
        let next = !self.clicking.load(Ordering::Acquire);
        self.set_clicking(next, overlay, ui);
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

fn interruptible_sleep(
    shared: &SharedState,
    duration: Duration,
    ui: &UiHandle,
    refresh_timer: bool,
) {
    let deadline = Instant::now() + duration;
    let mut last_tick = Instant::now();
    loop {
        if !shared.clicking.load(Ordering::Acquire) {
            break;
        }
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        if refresh_timer && now.duration_since(last_tick) >= Duration::from_millis(120) {
            ui.request_repaint();
            last_tick = now;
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

fn run_clicker_worker(shared: Arc<SharedState>, overlay: OverlayHandle, ui: UiHandle) {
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
                shared.set_clicking(false, &overlay, &ui);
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
            shared.set_clicking(false, &overlay, &ui);
            continue;
        }

        if cfg.auto_stop_mode != AutoStopMode::None {
            ui.request_repaint();
        }

        let elapsed = cycle_start.elapsed();
        let target = Duration::from_micros(interval_us);
        if let Some(remaining) = target.checked_sub(elapsed) {
            interruptible_sleep(
                &shared,
                remaining,
                &ui,
                cfg.auto_stop_mode == AutoStopMode::Seconds,
            );
        }
    }
}

fn run_input_listener(
    shared: Arc<SharedState>,
    overlay: OverlayHandle,
    tray: TrayHandle,
    ui: UiHandle,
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
                ui.request_repaint();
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
                ui.request_repaint();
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
                ui.request_repaint();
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
                        ui.request_repaint();
                        recorded = true;
                    } else if vk == VK_F7 && !ctrl && !alt && !shift {
                        *shared.recording_hint.lock().unwrap() = Some(RecordingHint::F7Reserved);
                        ui.request_repaint();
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
                        ui.request_repaint();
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
                        shared.toggle_clicking(&overlay, &ui);
                    }
                } else {
                    let trigger_down = is_trigger_down(hotkey.trigger);
                    if trigger_down && !prev_trigger_down {
                        let (ctrl, alt, shift) = current_modifiers();
                        if hotkey.matches(ctrl, alt, shift) {
                            shared.toggle_clicking(&overlay, &ui);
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
                        shared.set_clicking(false, &overlay, &ui);
                    }
                } else if held_now && !hold_locked_until_release {
                    if !shared.clicking.load(Ordering::Acquire) {
                        if prev_trigger_down && !hotkey_fired {
                            hold_locked_until_release = true;
                        } else {
                            shared.set_clicking(true, &overlay, &ui);
                        }
                    }
                } else if !held_now && shared.clicking.load(Ordering::Acquire) {
                    shared.set_clicking(false, &overlay, &ui);
                }

                prev_trigger_down = trigger_down;
            }
        }

        thread::sleep(Duration::from_millis(5));
    }
}

fn main() {
    let mutex_name: Vec<u16> = "Local\\AutoclickerSingleInstanceMutex\0"
        .encode_utf16()
        .collect();
    let _instance_mutex = unsafe { CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr()) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        tray::show_main_window();
        return;
    }

    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let initial_cfg = AppConfig::load();
    let initial_lang = initial_cfg.language;
    let overlay = OverlayHandle::spawn(
        initial_cfg.overlay_position,
        initial_cfg.overlay_opacity,
        initial_lang,
        initial_cfg.theme,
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

    let ui_handle = UiHandle::new();

    let tray_shared = Arc::clone(&shared);
    let tray_overlay = overlay.clone();
    let tray_ui = ui_handle.clone();
    let tray_exit_overlay = overlay.clone();
    let tray = TrayHandle::spawn(
        initial_lang,
        move || {
            tray_shared.toggle_clicking(&tray_overlay, &tray_ui);
        },
        move || {
            tray_exit_overlay.set_visible(false);
        },
    );

    let worker_state = Arc::clone(&shared);
    let worker_overlay = overlay.clone();
    let worker_ui = ui_handle.clone();
    thread::spawn(move || run_clicker_worker(worker_state, worker_overlay, worker_ui));

    let listener_state = Arc::clone(&shared);
    let listener_overlay = overlay.clone();
    let listener_tray = tray.clone();
    let listener_ui = ui_handle.clone();
    thread::spawn(move || {
        run_input_listener(listener_state, listener_overlay, listener_tray, listener_ui)
    });

    ui::run_window(shared, overlay, tray, ui_handle);
}
