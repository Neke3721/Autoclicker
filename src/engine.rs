use crate::config::{
    AppConfig, AutoStopMode, ClickButton, ClickPositionMode, ClickType, Hotkey, Trigger,
    TriggerMode, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2,
};
use crate::overlay::OverlayHandle;
use crate::tray::TrayHandle;
use crate::ui::UiHandle;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const INPUT_MOUSE: u32 = 0;
const INPUT_KEYBOARD: u32 = 1;
const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
const KEYEVENTF_KEYUP: u32 = 0x0002;

const VK_LBUTTON: i32 = 0x01;
const VK_RETURN: i32 = 0x0D;
const VK_SHIFT: u32 = 0x10;
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_ESCAPE: u32 = 0x1B;
const VK_SPACE: i32 = 0x20;
const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;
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
const WM_APP_WAKE: u32 = 0x8030;
const PM_REMOVE: u32 = 0x0001;
const HOTKEY_ID: i32 = 1;
const EXIT_HOTKEY_ID: i32 = 2;

const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
const WAVE_FORMAT_PCM: u16 = 1;
const CALLBACK_NULL: u32 = 0;
const WHDR_DONE: u32 = 0x0000_0001;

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
#[derive(Clone, Copy)]
struct KEYBDINPUT {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
union InputUnion {
    mi: MOUSEINPUT,
    ki: KEYBDINPUT,
}

#[repr(C)]
struct INPUT {
    type_: u32,
    u: InputUnion,
}

const GW_OWNER: u32 = 4;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOOLWINDOW: i32 = 0x0000_0080;
const DWMWA_CLOAKED: u32 = 14;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

type EnumWindowsProc = unsafe extern "system" fn(hwnd: *mut c_void, l_param: isize) -> i32;

#[link(name = "dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(
        hwnd: *mut c_void,
        dw_attribute: u32,
        pv_attribute: *mut c_void,
        cb_attribute: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> *mut c_void;
    fn QueryFullProcessImageNameW(
        h_process: *mut c_void,
        dw_flags: u32,
        lp_exe_name: *mut u16,
        lpdw_size: *mut u32,
    ) -> i32;
    fn CloseHandle(h_object: *mut c_void) -> i32;
}

#[repr(C)]
struct WAVEFORMATEX {
    w_format_tag: u16,
    n_channels: u16,
    n_samples_per_sec: u32,
    n_avg_bytes_per_sec: u32,
    n_block_align: u16,
    w_bits_per_sample: u16,
    cb_size: u16,
}

#[repr(C)]
struct WAVEHDR {
    lp_data: *mut u8,
    dw_buffer_length: u32,
    dw_bytes_recorded: u32,
    dw_user: usize,
    dw_flags: u32,
    dw_loops: u32,
    lp_next: *mut WAVEHDR,
    reserved: usize,
}

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(u_period: u32) -> u32;
    fn timeEndPeriod(u_period: u32) -> u32;
    fn waveOutOpen(
        phwo: *mut *mut c_void,
        u_device_id: u32,
        pwfx: *const WAVEFORMATEX,
        dw_callback: usize,
        dw_instance: usize,
        fdw_open: u32,
    ) -> u32;
    fn waveOutPrepareHeader(hwo: *mut c_void, pwh: *mut WAVEHDR, cbwh: u32) -> u32;
    fn waveOutWrite(hwo: *mut c_void, pwh: *mut WAVEHDR, cbwh: u32) -> u32;
    fn waveOutUnprepareHeader(hwo: *mut c_void, pwh: *mut WAVEHDR, cbwh: u32) -> u32;
    fn waveOutReset(hwo: *mut c_void) -> u32;
    fn waveOutClose(hwo: *mut c_void) -> u32;
}

#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(v_key: i32) -> i16;
    fn SendInput(c_inputs: u32, p_inputs: *const INPUT, cb_size: i32) -> u32;
    fn MapVirtualKeyW(u_code: u32, u_map_type: u32) -> u32;
    fn GetCursorPos(lp_point: *mut POINT) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowTextW(h_wnd: *mut c_void, lp_string: *mut u16, n_max_count: i32) -> i32;
    fn GetWindowThreadProcessId(h_wnd: *mut c_void, lpdw_process_id: *mut u32) -> u32;
    fn EnumWindows(lp_enum_func: EnumWindowsProc, l_param: isize) -> i32;
    fn IsWindowVisible(h_wnd: *mut c_void) -> i32;
    fn GetWindow(h_wnd: *mut c_void, u_cmd: u32) -> *mut c_void;
    fn GetWindowLongW(h_wnd: *mut c_void, n_index: i32) -> i32;
    fn RegisterHotKey(h_wnd: *mut c_void, id: i32, fs_modifiers: u32, vk: u32) -> i32;
    fn UnregisterHotKey(h_wnd: *mut c_void, id: i32) -> i32;
    fn GetMessageW(
        lp_msg: *mut MSG,
        h_wnd: *mut c_void,
        w_msg_filter_min: u32,
        w_msg_filter_max: u32,
    ) -> i32;
    fn PeekMessageW(
        lp_msg: *mut MSG,
        h_wnd: *mut c_void,
        w_msg_filter_min: u32,
        w_msg_filter_max: u32,
        w_remove_msg: u32,
    ) -> i32;
    fn PostThreadMessageW(id_thread: u32, msg: u32, w_param: usize, l_param: isize) -> i32;
}

struct HighResTimer;

impl HighResTimer {
    fn acquire() -> Self {
        unsafe {
            timeBeginPeriod(1);
        }
        Self
    }
}

impl Drop for HighResTimer {
    fn drop(&mut self) {
        unsafe {
            timeEndPeriod(1);
        }
    }
}

enum AudioCmd {
    Play(bool),
    Warmup,
    Close,
}

static AUDIO_TX: OnceLock<mpsc::Sender<AudioCmd>> = OnceLock::new();

fn chime_note_sample(freq: f32, t: f32, dur: f32, tau: f32) -> f32 {
    if t < 0.0 || t >= dur {
        return 0.0;
    }
    let pi = std::f32::consts::PI;
    let attack_dur = 0.005;
    let attack = if t < attack_dur {
        0.5 * (1.0 - (pi * t / attack_dur).cos())
    } else {
        1.0
    };
    let release_dur = 0.018;
    let release_start = (dur - release_dur).max(0.0);
    let release = if t > release_start {
        0.5 * (1.0 + (pi * (t - release_start) / release_dur).cos())
    } else {
        1.0
    };
    let decay = (-t / tau).exp();
    let overtone_decay = (-t / (tau * 0.35)).exp();
    let fundamental = (2.0 * pi * freq * t).sin() * 0.90 * decay;
    let overtone = (2.0 * pi * freq * 2.0 * t).sin() * 0.10 * overtone_decay;
    (fundamental + overtone) * attack * release
}

fn build_chime_pcm(freq1: f32, freq2: f32, amplitude: f32) -> Vec<u8> {
    let sample_rate: u32 = 44_100;
    let lead_samples = (sample_rate * 8 / 1000) as usize;
    let body_samples = (sample_rate * 190 / 1000) as usize;
    let tail_samples = (sample_rate * 35 / 1000) as usize;
    let total_samples = lead_samples + body_samples + tail_samples;
    let mut pcm_bytes = Vec::with_capacity(total_samples * 4);

    for _ in 0..lead_samples {
        pcm_bytes.extend_from_slice(&0i16.to_le_bytes());
        pcm_bytes.extend_from_slice(&0i16.to_le_bytes());
    }

    for i in 0..body_samples {
        let t = i as f32 / sample_rate as f32;
        let n1 = chime_note_sample(freq1, t, 0.085, 0.028);
        let n2 = chime_note_sample(freq2, t - 0.048, 0.140, 0.048);
        let sample = (n1 + n2) * amplitude;
        let pcm = (sample.clamp(-1.0, 1.0) * 32767.0) as i16;
        pcm_bytes.extend_from_slice(&pcm.to_le_bytes());
        pcm_bytes.extend_from_slice(&pcm.to_le_bytes());
    }

    for _ in 0..tail_samples {
        pcm_bytes.extend_from_slice(&0i16.to_le_bytes());
        pcm_bytes.extend_from_slice(&0i16.to_le_bytes());
    }
    pcm_bytes
}

fn play_wave_buffer(
    hwo: *mut c_void,
    data: &[u8],
    rx: &mpsc::Receiver<AudioCmd>,
    pending: &mut Option<AudioCmd>,
    interruptible: bool,
) -> bool {
    unsafe {
        let mut hdr = WAVEHDR {
            lp_data: data.as_ptr() as *mut u8,
            dw_buffer_length: data.len() as u32,
            dw_bytes_recorded: 0,
            dw_user: 0,
            dw_flags: 0,
            dw_loops: 0,
            lp_next: null_mut(),
            reserved: 0,
        };

        if waveOutPrepareHeader(hwo, &mut hdr, size_of::<WAVEHDR>() as u32) != 0 {
            return false;
        }
        let ok = if waveOutWrite(hwo, &mut hdr, size_of::<WAVEHDR>() as u32) == 0 {
            let start = Instant::now();
            while (std::ptr::read_volatile(&hdr.dw_flags) & WHDR_DONE) == 0 {
                if interruptible {
                    if let Ok(newer) = rx.recv_timeout(Duration::from_millis(4)) {
                        *pending = Some(newer);
                        waveOutReset(hwo);
                        break;
                    }
                } else {
                    thread::sleep(Duration::from_millis(4));
                }
                if start.elapsed() > Duration::from_millis(700) {
                    waveOutReset(hwo);
                    break;
                }
            }
            true
        } else {
            false
        };
        waveOutUnprepareHeader(hwo, &mut hdr, size_of::<WAVEHDR>() as u32);
        ok
    }
}

fn spawn_audio_thread() -> mpsc::Sender<AudioCmd> {
    let (tx, rx) = mpsc::channel::<AudioCmd>();
    thread::spawn(move || {
        let pcm_warmup_cold = vec![0u8; (44_100 * 180 / 1000) * 4];
        let pcm_on = build_chime_pcm(659.25, 987.77, 0.30);
        let pcm_off = build_chime_pcm(587.33, 392.00, 0.26);

        let fmt = WAVEFORMATEX {
            w_format_tag: WAVE_FORMAT_PCM,
            n_channels: 2,
            n_samples_per_sec: 44_100,
            n_avg_bytes_per_sec: 44_100 * 4,
            n_block_align: 4,
            w_bits_per_sample: 16,
            cb_size: 0,
        };

        let mut hwo: *mut c_void = null_mut();
        let mut pending: Option<AudioCmd> = None;

        loop {
            let mut cmd = match pending.take() {
                Some(v) => v,
                None => {
                    if hwo.is_null() {
                        match rx.recv() {
                            Ok(v) => v,
                            Err(_) => break,
                        }
                    } else {
                        match rx.recv_timeout(Duration::from_secs(60)) {
                            Ok(v) => v,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                unsafe {
                                    waveOutClose(hwo);
                                }
                                hwo = null_mut();
                                continue;
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                }
            };
            while let Ok(newer) = rx.try_recv() {
                cmd = newer;
            }

            match cmd {
                AudioCmd::Close => {
                    if !hwo.is_null() {
                        unsafe {
                            waveOutReset(hwo);
                            waveOutClose(hwo);
                        }
                        hwo = null_mut();
                    }
                    continue;
                }
                AudioCmd::Warmup => {
                    if hwo.is_null() {
                        unsafe {
                            if waveOutOpen(
                                &mut hwo,
                                WAVE_MAPPER,
                                &fmt,
                                0,
                                0,
                                CALLBACK_NULL,
                            ) == 0
                                && !hwo.is_null()
                            {
                                if !play_wave_buffer(hwo, &pcm_warmup_cold, &rx, &mut pending, false)
                                {
                                    waveOutReset(hwo);
                                    waveOutClose(hwo);
                                    hwo = null_mut();
                                }
                            } else {
                                hwo = null_mut();
                            }
                        }
                    }
                    continue;
                }
                AudioCmd::Play(active) => {
                    let data = if active { &pcm_on } else { &pcm_off };
                    let mut played = false;

                    for _ in 0..2 {
                        let mut freshly_opened = false;
                        if hwo.is_null() {
                            unsafe {
                                if waveOutOpen(
                                    &mut hwo,
                                    WAVE_MAPPER,
                                    &fmt,
                                    0,
                                    0,
                                    CALLBACK_NULL,
                                ) != 0
                                    || hwo.is_null()
                                {
                                    hwo = null_mut();
                                    break;
                                }
                            }
                            freshly_opened = true;
                        }

                        if freshly_opened
                            && !play_wave_buffer(hwo, &pcm_warmup_cold, &rx, &mut pending, false)
                        {
                            unsafe {
                                waveOutReset(hwo);
                                waveOutClose(hwo);
                            }
                            hwo = null_mut();
                            continue;
                        }

                        if play_wave_buffer(hwo, data, &rx, &mut pending, true) {
                            played = true;
                            break;
                        }

                        unsafe {
                            waveOutReset(hwo);
                            waveOutClose(hwo);
                        }
                        hwo = null_mut();
                    }

                    if !played && !hwo.is_null() {
                        unsafe {
                            waveOutReset(hwo);
                            waveOutClose(hwo);
                        }
                        hwo = null_mut();
                    }
                }
            }
        }

        if !hwo.is_null() {
            unsafe {
                waveOutReset(hwo);
                waveOutClose(hwo);
            }
        }
    });
    tx
}

pub fn warmup_audio() {
    let tx = AUDIO_TX.get_or_init(spawn_audio_thread);
    let _ = tx.send(AudioCmd::Warmup);
}

pub fn close_audio() {
    if let Some(tx) = AUDIO_TX.get() {
        let _ = tx.send(AudioCmd::Close);
    }
}

pub fn play_toggle_sound(active: bool) {
    let tx = AUDIO_TX.get_or_init(spawn_audio_thread);
    let _ = tx.send(AudioCmd::Play(active));
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenWindowInfo {
    pub title: String,
    pub process: String,
}

unsafe fn get_window_process_name(hwnd: *mut c_void) -> String {
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == 0 {
        return String::new();
    }
    let hproc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if hproc.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 512];
    let mut size = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(hproc, 0, buf.as_mut_ptr(), &mut size);
    CloseHandle(hproc);
    if ok == 0 || size == 0 {
        return String::new();
    }
    let full = String::from_utf16_lossy(&buf[..size as usize]);
    full.rsplit(['\\', '/']).next().unwrap_or("").to_string()
}

unsafe fn get_window_title(hwnd: *mut c_void) -> String {
    let mut buf = [0u16; 256];
    let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

unsafe extern "system" fn enum_windows_cb(hwnd: *mut c_void, l_param: isize) -> i32 {
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    if !GetWindow(hwnd, GW_OWNER).is_null() {
        return 1;
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
    if (ex_style & WS_EX_TOOLWINDOW) != 0 {
        return 1;
    }
    let mut cloaked: u32 = 0;
    if DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut c_void,
        size_of::<u32>() as u32,
    ) == 0
        && cloaked != 0
    {
        return 1;
    }

    let title = get_window_title(hwnd);
    let trimmed = title.trim();
    if trimmed.is_empty() || trimmed == "Autoclicker" || trimmed == "Program Manager" {
        return 1;
    }
    let process = get_window_process_name(hwnd);
    if process.eq_ignore_ascii_case("autoclicker.exe") {
        return 1;
    }
    let list = &mut *(l_param as *mut Vec<OpenWindowInfo>);
    let dup = if !process.is_empty() {
        list.iter()
            .any(|w| w.process.eq_ignore_ascii_case(&process))
    } else {
        list.iter().any(|w| w.title == trimmed)
    };
    if !dup {
        list.push(OpenWindowInfo {
            title: trimmed.to_string(),
            process,
        });
    }
    1
}

pub fn list_open_windows() -> Vec<OpenWindowInfo> {
    let mut list: Vec<OpenWindowInfo> = Vec::new();
    unsafe {
        EnumWindows(enum_windows_cb, &mut list as *mut Vec<OpenWindowInfo> as isize);
    }
    list.sort_by_key(|w| {
        if !w.process.is_empty() {
            w.process.to_lowercase()
        } else {
            w.title.to_lowercase()
        }
    });
    list
}

fn is_window_lock_blocked(cfg: &AppConfig) -> bool {
    if !cfg.window_lock_enabled || !cfg.has_window_lock_target() {
        return false;
    }
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return true;
        }
        if !cfg.window_lock_process.is_empty() {
            let proc_name = get_window_process_name(hwnd);
            return !proc_name.eq_ignore_ascii_case(&cfg.window_lock_process);
        }
        let title = get_window_title(hwnd);
        title != cfg.window_lock_title
    }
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

pub fn current_modifiers() -> (bool, bool, bool) {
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
        u: InputUnion {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouse_data: 0,
                dw_flags,
                time: 0,
                dw_extra_info: 0,
            },
        },
    };
    unsafe {
        SendInput(1, &input, size_of::<INPUT>() as i32);
    }
}

fn is_extended_vk(vk: u32) -> bool {
    matches!(
        vk,
        0x21..=0x28 | 0x2D | 0x2E | 0x6F | 0x90 | 0xA3 | 0xA5
    )
}

fn send_key_event(vk: u32, key_up: bool) {
    let scan = unsafe { MapVirtualKeyW(vk, 0) as u16 };
    let mut flags = if key_up { KEYEVENTF_KEYUP } else { 0 };
    if is_extended_vk(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let input = INPUT {
        type_: INPUT_KEYBOARD,
        u: InputUnion {
            ki: KEYBDINPUT {
                w_vk: vk as u16,
                w_scan: scan,
                dw_flags: flags,
                time: 0,
                dw_extra_info: 0,
            },
        },
    };
    unsafe {
        SendInput(1, &input, size_of::<INPUT>() as i32);
    }
}

fn mouse_flags(button: ClickButton) -> Option<(u32, u32)> {
    match button {
        ClickButton::Left => Some((MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)),
        ClickButton::Right => Some((MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)),
        ClickButton::Middle => Some((MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP)),
        ClickButton::Keyboard => None,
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

fn is_bindable_vk(vk: u32, allow_mouse: bool) -> bool {
    match vk {
        VK_RBUTTON | VK_MBUTTON | VK_XBUTTON1 | VK_XBUTTON2 => allow_mouse,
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RecordingMode {
    None = 0,
    StartHotkey = 1,
    ExitHotkey = 2,
    PressKey = 3,
}

impl RecordingMode {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => RecordingMode::StartHotkey,
            2 => RecordingMode::ExitHotkey,
            3 => RecordingMode::PressKey,
            _ => RecordingMode::None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RecordingHint {
    HotkeyConflict,
}

pub struct SharedState {
    pub clicking: AtomicBool,
    pub lock_paused: AtomicBool,
    pub simulating_click: AtomicBool,
    recording_mode: AtomicU8,
    pub picking_point: AtomicBool,
    pub config: Mutex<AppConfig>,
    pub recording_hint: Mutex<Option<RecordingHint>>,
    pub session_clicks: AtomicU64,
    pub session_start: Mutex<Option<Instant>>,
    click_wake: (Mutex<bool>, Condvar),
    listener_tid: AtomicU32,
}

impl SharedState {
    pub fn new(initial_cfg: AppConfig) -> Self {
        Self {
            clicking: AtomicBool::new(false),
            lock_paused: AtomicBool::new(false),
            simulating_click: AtomicBool::new(false),
            recording_mode: AtomicU8::new(RecordingMode::None as u8),
            picking_point: AtomicBool::new(false),
            config: Mutex::new(initial_cfg),
            recording_hint: Mutex::new(None),
            session_clicks: AtomicU64::new(0),
            session_start: Mutex::new(None),
            click_wake: (Mutex::new(false), Condvar::new()),
            listener_tid: AtomicU32::new(0),
        }
    }

    pub fn recording_mode(&self) -> RecordingMode {
        RecordingMode::from_u8(self.recording_mode.load(Ordering::Acquire))
    }

    pub fn set_recording_mode(&self, mode: RecordingMode) {
        self.recording_mode.store(mode as u8, Ordering::Release);
        self.wake_listener();
    }

    pub fn wake_listener(&self) {
        let tid = self.listener_tid.load(Ordering::Acquire);
        if tid != 0 {
            unsafe {
                PostThreadMessageW(tid, WM_APP_WAKE, 0, 0);
            }
        }
    }

    pub fn set_lock_paused(&self, paused: bool, overlay: &OverlayHandle, ui: &UiHandle) {
        let prev = self.lock_paused.swap(paused, Ordering::AcqRel);
        if prev != paused {
            overlay.set_paused(paused);
            ui.request_repaint();
        }
    }

    pub fn set_clicking(&self, active: bool, overlay: &OverlayHandle, ui: &UiHandle) {
        let prev = self.clicking.swap(active, Ordering::AcqRel);
        if active && !prev {
            self.session_clicks.store(0, Ordering::Release);
            *self.session_start.lock().unwrap() = Some(Instant::now());
        } else if !active {
            *self.session_start.lock().unwrap() = None;
        }

        let (overlay_enabled, sound_enabled, initial_paused) = {
            let cfg = self.config.lock().unwrap();
            let paused = active && is_window_lock_blocked(&cfg);
            (cfg.overlay_enabled, cfg.sound_feedback, paused)
        };
        self.lock_paused.store(initial_paused, Ordering::Release);

        {
            let mut guard = self.click_wake.0.lock().unwrap();
            *guard = active;
            self.click_wake.1.notify_all();
        }

        if active != prev && sound_enabled {
            play_toggle_sound(active);
        }
        if active {
            overlay.set_paused(initial_paused);
        }
        overlay.set_visible(active && overlay_enabled);
        ui.request_repaint();
    }

    pub fn toggle_clicking(&self, overlay: &OverlayHandle, ui: &UiHandle) {
        let next = !self.clicking.load(Ordering::Acquire);
        self.set_clicking(next, overlay, ui);
    }
}

fn snapshot_all_keys(allow_mouse: bool) -> [bool; 256] {
    let mut state = [false; 256];
    for vk in 1..255u32 {
        if is_bindable_vk(vk, allow_mouse) {
            state[vk as usize] = is_vk_down(vk as i32);
        }
    }
    state
}

fn register_hotkey_id(id: i32, hotkey: Hotkey) -> bool {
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
    unsafe { RegisterHotKey(null_mut(), id, mods, vk) != 0 }
}

fn unregister_hotkey_id(id: i32) {
    unsafe {
        UnregisterHotKey(null_mut(), id);
    }
}

fn precise_sleep(
    shared: &SharedState,
    deadline: Instant,
    ui: Option<&UiHandle>,
    refresh_timer: bool,
) {
    let mut last_tick = Instant::now();
    loop {
        if !shared.clicking.load(Ordering::Acquire) {
            return;
        }
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        if refresh_timer && now.duration_since(last_tick) >= Duration::from_millis(120) {
            if let Some(u) = ui {
                u.request_repaint();
            }
            last_tick = now;
        }
        let remaining = deadline - now;
        if remaining > Duration::from_micros(2200) {
            let chunk = (remaining - Duration::from_micros(1500)).min(Duration::from_millis(6));
            thread::sleep(chunk);
        } else {
            std::hint::spin_loop();
        }
    }
}

fn perform_single_action(shared: &SharedState, button: ClickButton, key_vk: u32, hold_us: u64) {
    shared.simulating_click.store(true, Ordering::Release);
    if let Some((down_flag, up_flag)) = mouse_flags(button) {
        send_mouse_flag(down_flag);
        if hold_us > 0 {
            precise_sleep(
                shared,
                Instant::now() + Duration::from_micros(hold_us),
                None,
                false,
            );
        }
        send_mouse_flag(up_flag);
    } else {
        send_key_event(key_vk, false);
        if hold_us > 0 {
            precise_sleep(
                shared,
                Instant::now() + Duration::from_micros(hold_us),
                None,
                false,
            );
        }
        send_key_event(key_vk, true);
    }
    shared.simulating_click.store(false, Ordering::Release);
}

pub fn run_clicker_worker(shared: Arc<SharedState>, overlay: OverlayHandle, ui: UiHandle) {
    let mut rng = FastRng::new();

    loop {
        {
            let mut active = shared.click_wake.0.lock().unwrap();
            while !*active {
                active = shared.click_wake.1.wait(active).unwrap();
            }
        }

        let _timer_guard = HighResTimer::acquire();

        while shared.clicking.load(Ordering::Acquire) {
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
                    break;
                }
            }

            if is_window_lock_blocked(&cfg) {
                shared.set_lock_paused(true, &overlay, &ui);
                thread::sleep(Duration::from_millis(60));
                continue;
            }
            shared.set_lock_paused(false, &overlay, &ui);

            let cycle_start = Instant::now();

            let cps = if cfg.random_cps {
                rng.range_f64(
                    cfg.cps_min.max(1) as f64,
                    cfg.cps_max.max(cfg.cps_min) as f64,
                )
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

            if cfg.click_button != ClickButton::Keyboard
                && cfg.position_mode == ClickPositionMode::Fixed
            {
                unsafe {
                    SetCursorPos(cfg.fixed_x, cfg.fixed_y);
                }
            }

            perform_single_action(&shared, cfg.click_button, cfg.click_key_vk, hold_us);

            if cfg.click_type == ClickType::Double && shared.clicking.load(Ordering::Acquire) {
                let gap_us = rng.range_u64(22_000, 38_000).min(interval_us / 4);
                precise_sleep(
                    &shared,
                    Instant::now() + Duration::from_micros(gap_us),
                    None,
                    false,
                );
                if shared.clicking.load(Ordering::Acquire) {
                    if cfg.click_button != ClickButton::Keyboard
                        && cfg.position_mode == ClickPositionMode::Fixed
                    {
                        unsafe {
                            SetCursorPos(cfg.fixed_x, cfg.fixed_y);
                        }
                    }
                    perform_single_action(&shared, cfg.click_button, cfg.click_key_vk, hold_us);
                }
            }

            let total_clicks = shared.session_clicks.fetch_add(1, Ordering::AcqRel) + 1;

            if cfg.auto_stop_mode == AutoStopMode::Clicks
                && total_clicks >= cfg.auto_stop_clicks as u64
            {
                shared.set_clicking(false, &overlay, &ui);
                break;
            }

            if cfg.auto_stop_mode != AutoStopMode::None {
                ui.request_repaint();
            }

            let target_deadline = cycle_start + Duration::from_micros(interval_us);
            precise_sleep(
                &shared,
                target_deadline,
                Some(&ui),
                cfg.auto_stop_mode == AutoStopMode::Seconds,
            );
        }
    }
}

pub fn run_input_listener(
    shared: Arc<SharedState>,
    overlay: OverlayHandle,
    tray: TrayHandle,
    ui: UiHandle,
) {
    let tid = unsafe { GetCurrentThreadId() };
    shared.listener_tid.store(tid, Ordering::Release);

    let mut msg = MSG {
        hwnd: null_mut(),
        message: 0,
        w_param: 0,
        l_param: 0,
        time: 0,
        pt: POINT { x: 0, y: 0 },
    };
    unsafe {
        PeekMessageW(&mut msg, null_mut(), 0, 0, 0);
    }

    let mut last_rec_mode = RecordingMode::None;
    let mut rec_prev_down = [false; 256];
    let mut rec_prev_mods = (false, false, false);

    let mut was_picking_point = false;
    let mut pick_prev_lmb = false;
    let mut pick_prev_space = false;
    let mut pick_prev_enter = false;
    let mut pick_prev_esc = false;

    let mut registered_start: Option<Hotkey> = None;
    let mut registered_exit: Option<Hotkey> = None;
    let mut prev_trigger_down = is_trigger_down(shared.config.lock().unwrap().hotkey.trigger);
    let mut prev_exit_down = shared
        .config
        .lock()
        .unwrap()
        .exit_hotkey
        .map(|h| is_trigger_down(h.trigger))
        .unwrap_or(false);
    let mut hold_locked_until_release = false;

    loop {
        if shared.picking_point.load(Ordering::Acquire) {
            if !was_picking_point {
                was_picking_point = true;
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
                was_picking_point = false;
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
                    cfg.sync_active_profile();
                    cfg.save();
                }
                shared.picking_point.store(false, Ordering::Release);
                was_picking_point = false;
                ui.request_repaint();
            }

            pick_prev_lmb = lmb;
            pick_prev_space = space;
            pick_prev_enter = enter;
            pick_prev_esc = esc;

            thread::sleep(Duration::from_millis(8));
            continue;
        } else if was_picking_point {
            was_picking_point = false;
        }

        let rec_mode = shared.recording_mode();
        if rec_mode != RecordingMode::None {
            let allow_mouse = rec_mode != RecordingMode::PressKey;
            if last_rec_mode != rec_mode {
                if registered_start.take().is_some() {
                    unregister_hotkey_id(HOTKEY_ID);
                }
                if registered_exit.take().is_some() {
                    unregister_hotkey_id(EXIT_HOTKEY_ID);
                }
                rec_prev_down = snapshot_all_keys(allow_mouse);
                rec_prev_mods = current_modifiers();
                last_rec_mode = rec_mode;
            }

            let mods = current_modifiers();
            if mods != rec_prev_mods {
                rec_prev_mods = mods;
                ui.request_repaint();
            }

            let (ctrl, alt, shift) = mods;
            let mut finished = false;

            for vk in 1..255u32 {
                if !is_bindable_vk(vk, allow_mouse) {
                    continue;
                }
                let down = is_vk_down(vk as i32);
                let prev = rec_prev_down[vk as usize];
                rec_prev_down[vk as usize] = down;

                if down && !prev && !finished {
                    if vk == VK_ESCAPE && !ctrl && !alt && !shift {
                        shared.set_recording_mode(RecordingMode::None);
                        *shared.recording_hint.lock().unwrap() = None;
                        ui.request_repaint();
                        finished = true;
                        continue;
                    }

                    match rec_mode {
                        RecordingMode::StartHotkey => {
                            let candidate = Hotkey {
                                ctrl,
                                alt,
                                shift,
                                trigger: Trigger::from_vk(vk),
                            };
                            let exit_hk = shared.config.lock().unwrap().exit_hotkey;
                            if exit_hk == Some(candidate) {
                                *shared.recording_hint.lock().unwrap() =
                                    Some(RecordingHint::HotkeyConflict);
                                ui.request_repaint();
                            } else {
                                {
                                    let mut cfg = shared.config.lock().unwrap();
                                    cfg.hotkey = candidate;
                                    cfg.sync_active_profile();
                                    cfg.save();
                                }
                                *shared.recording_hint.lock().unwrap() = None;
                                shared.set_recording_mode(RecordingMode::None);
                                prev_trigger_down = true;
                                hold_locked_until_release = true;
                                ui.request_repaint();
                                finished = true;
                            }
                        }
                        RecordingMode::ExitHotkey => {
                            let candidate = Hotkey {
                                ctrl,
                                alt,
                                shift,
                                trigger: Trigger::from_vk(vk),
                            };
                            let start_hk = shared.config.lock().unwrap().hotkey;
                            if start_hk == candidate {
                                *shared.recording_hint.lock().unwrap() =
                                    Some(RecordingHint::HotkeyConflict);
                                ui.request_repaint();
                            } else {
                                {
                                    let mut cfg = shared.config.lock().unwrap();
                                    cfg.exit_hotkey = Some(candidate);
                                    cfg.save();
                                }
                                *shared.recording_hint.lock().unwrap() = None;
                                shared.set_recording_mode(RecordingMode::None);
                                prev_exit_down = true;
                                ui.request_repaint();
                                finished = true;
                            }
                        }
                        RecordingMode::PressKey => {
                            {
                                let mut cfg = shared.config.lock().unwrap();
                                cfg.click_key_vk = vk;
                                cfg.click_button = ClickButton::Keyboard;
                                cfg.sync_active_profile();
                                cfg.save();
                            }
                            *shared.recording_hint.lock().unwrap() = None;
                            shared.set_recording_mode(RecordingMode::None);
                            ui.request_repaint();
                            finished = true;
                        }
                        RecordingMode::None => {}
                    }
                }
            }

            if finished {
                last_rec_mode = RecordingMode::None;
            }

            thread::sleep(Duration::from_millis(5));
            continue;
        }

        if last_rec_mode != RecordingMode::None {
            last_rec_mode = RecordingMode::None;
            let (hk, ex) = {
                let cfg = shared.config.lock().unwrap();
                (cfg.hotkey, cfg.exit_hotkey)
            };
            prev_trigger_down = is_trigger_down(hk.trigger);
            prev_exit_down = ex.map(|h| is_trigger_down(h.trigger)).unwrap_or(false);
        }

        let (hotkey, exit_hotkey, trigger_mode, click_button) = {
            let cfg = shared.config.lock().unwrap();
            (
                cfg.hotkey,
                cfg.exit_hotkey,
                cfg.trigger_mode,
                cfg.click_button,
            )
        };

        if registered_start != Some(hotkey) {
            if registered_start.take().is_some() {
                unregister_hotkey_id(HOTKEY_ID);
            }
            if !hotkey.trigger.is_mouse() && register_hotkey_id(HOTKEY_ID, hotkey) {
                registered_start = Some(hotkey);
            }
            prev_trigger_down = is_trigger_down(hotkey.trigger);
            hold_locked_until_release = false;
        }

        if registered_exit != exit_hotkey {
            if registered_exit.take().is_some() {
                unregister_hotkey_id(EXIT_HOTKEY_ID);
            }
            if let Some(ex) = exit_hotkey {
                if !ex.trigger.is_mouse() && register_hotkey_id(EXIT_HOTKEY_ID, ex) {
                    registered_exit = Some(ex);
                }
                prev_exit_down = is_trigger_down(ex.trigger);
            } else {
                prev_exit_down = false;
            }
        }

        let can_block_idle = trigger_mode == TriggerMode::Toggle
            && registered_start.is_some()
            && (exit_hotkey.is_none() || registered_exit.is_some());

        let mut start_fired = false;
        let mut exit_fired = false;

        if can_block_idle {
            if unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
                if msg.message == WM_HOTKEY {
                    if msg.w_param == HOTKEY_ID as usize {
                        start_fired = true;
                    } else if msg.w_param == EXIT_HOTKEY_ID as usize {
                        exit_fired = true;
                    }
                }
            }
            while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if msg.message == WM_HOTKEY {
                    if msg.w_param == HOTKEY_ID as usize {
                        start_fired = true;
                    } else if msg.w_param == EXIT_HOTKEY_ID as usize {
                        exit_fired = true;
                    }
                }
            }
        } else {
            while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if msg.message == WM_HOTKEY {
                    if msg.w_param == HOTKEY_ID as usize {
                        start_fired = true;
                    } else if msg.w_param == EXIT_HOTKEY_ID as usize {
                        exit_fired = true;
                    }
                }
            }
        }

        if exit_fired {
            tray.remove();
            thread::sleep(Duration::from_millis(30));
            std::process::exit(0);
        }

        if let Some(ex) = exit_hotkey {
            if registered_exit.is_none() {
                let ex_down = is_trigger_down(ex.trigger);
                if ex_down && !prev_exit_down {
                    let (ctrl, alt, shift) = current_modifiers();
                    if ex.matches(ctrl, alt, shift) {
                        tray.remove();
                        thread::sleep(Duration::from_millis(30));
                        std::process::exit(0);
                    }
                }
                prev_exit_down = ex_down;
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
                if registered_start.is_some() {
                    if start_fired {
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
                        if prev_trigger_down && !start_fired {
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

        if !can_block_idle {
            thread::sleep(Duration::from_millis(5));
        }
    }
}
