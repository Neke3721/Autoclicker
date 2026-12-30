#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod engine;
mod gfx;
mod overlay;
mod tray;
mod ui;

use config::AppConfig;
use engine::{run_clicker_worker, run_input_listener, RecordingMode, SharedState};
use overlay::OverlayHandle;
use std::ffi::c_void;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use tray::TrayHandle;
use ui::UiHandle;

const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
const ERROR_ALREADY_EXISTS: u32 = 183;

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
    if initial_cfg.sound_feedback {
        engine::warmup_audio();
    }
    let overlay = OverlayHandle::spawn(
        initial_cfg.overlay_position,
        initial_cfg.overlay_opacity,
        initial_lang,
        initial_cfg.theme,
    );

    let shared = Arc::new(SharedState::new(initial_cfg));
    let ui_handle = UiHandle::new();

    let tray_shared = Arc::clone(&shared);
    let tray_overlay = overlay.clone();
    let tray_ui = ui_handle.clone();
    let tray_exit_overlay = overlay.clone();
    let tray_profiles_shared = Arc::clone(&shared);
    let tray_select_shared = Arc::clone(&shared);
    let tray_select_overlay = overlay.clone();
    let tray_select_ui = ui_handle.clone();
    let tray = TrayHandle::spawn(
        initial_lang,
        move || {
            tray_shared.toggle_clicking(&tray_overlay, &tray_ui);
        },
        move || {
            tray_exit_overlay.set_visible(false);
        },
        move || {
            let cfg = tray_profiles_shared.config.lock().unwrap();
            (
                cfg.active_profile,
                [
                    cfg.profile_display_name(0),
                    cfg.profile_display_name(1),
                    cfg.profile_display_name(2),
                ],
            )
        },
        move |idx| {
            let changed = {
                let cfg = tray_select_shared.config.lock().unwrap();
                cfg.active_profile != idx
            };
            if changed {
                if tray_select_shared.clicking.load(Ordering::Acquire) {
                    tray_select_shared.set_clicking(false, &tray_select_overlay, &tray_select_ui);
                }
                tray_select_shared.set_recording_mode(RecordingMode::None);
                tray_select_shared
                    .picking_point
                    .store(false, Ordering::Release);
                *tray_select_shared.recording_hint.lock().unwrap() = None;
                {
                    let mut cfg = tray_select_shared.config.lock().unwrap();
                    cfg.switch_profile(idx);
                    cfg.save();
                }
                tray_select_shared.wake_listener();
                tray_select_ui.request_repaint();
            }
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
