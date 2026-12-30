use crate::config::Language;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;

const WM_COMMAND: u32 = 0x0111;
const WM_LBUTTONUP: isize = 0x0202;
const WM_LBUTTONDBLCLK: isize = 0x0203;
const WM_RBUTTONUP: isize = 0x0205;
const WM_TRAY_CALLBACK: u32 = 0x8010;
const WM_TRAY_REMOVE: u32 = 0x8011;

const NIF_MESSAGE: u32 = 0x0000_0001;
const NIF_ICON: u32 = 0x0000_0002;
const NIF_TIP: u32 = 0x0000_0004;

const NIM_ADD: u32 = 0x0000_0000;
const NIM_DELETE: u32 = 0x0000_0002;

const IMAGE_ICON: u32 = 1;
const LR_DEFAULTCOLOR: u32 = 0x0000;
const IDI_APPLICATION: *const u16 = 32512 as *const u16;

const MF_STRING: u32 = 0x0000_0000;
const MF_CHECKED: u32 = 0x0000_0008;
const MF_SEPARATOR: u32 = 0x0000_0800;
const TPM_LEFTALIGN: u32 = 0x0000;
const TPM_RIGHTBUTTON: u32 = 0x0002;
const TPM_BOTTOMALIGN: u32 = 0x0020;

const SW_HIDE: i32 = 0;
const SW_RESTORE: i32 = 9;
const SW_SHOW: i32 = 5;

const CMD_SHOW: usize = 1001;
const CMD_TOGGLE: usize = 1002;
const CMD_EXIT: usize = 1003;
const CMD_PROFILE_0: usize = 1010;
const CMD_PROFILE_2: usize = 1012;

type WndProc =
    unsafe extern "system" fn(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;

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
struct NOTIFYICONDATAW {
    cb_size: u32,
    h_wnd: *mut c_void,
    u_id: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: *mut c_void,
    sz_tip: [u16; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [u16; 256],
    u_timeout_or_version: u32,
    sz_info_title: [u16; 64],
    dw_info_flags: u32,
    guid_item: [u8; 16],
    h_balloon_icon: *mut c_void,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
}

#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NOTIFYICONDATAW) -> i32;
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
    fn DispatchMessageW(lp_msg: *const MSG) -> isize;
    fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn LoadImageW(
        h_inst: *mut c_void,
        name: *const u16,
        image_type: u32,
        cx: i32,
        cy: i32,
        fu_load: u32,
    ) -> *mut c_void;
    fn LoadIconW(h_inst: *mut c_void, lp_icon_name: *const u16) -> *mut c_void;
    fn CreatePopupMenu() -> *mut c_void;
    fn AppendMenuW(
        h_menu: *mut c_void,
        u_flags: u32,
        u_id_new_item: usize,
        lp_new_item: *const u16,
    ) -> i32;
    fn TrackPopupMenu(
        h_menu: *mut c_void,
        u_flags: u32,
        x: i32,
        y: i32,
        n_reserved: i32,
        h_wnd: *mut c_void,
        prc_rect: *const c_void,
    ) -> i32;
    fn DestroyMenu(h_menu: *mut c_void) -> i32;
    fn GetCursorPos(lp_point: *mut POINT) -> i32;
    fn SetForegroundWindow(h_wnd: *mut c_void) -> i32;
    fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> *mut c_void;
    fn ShowWindow(h_wnd: *mut c_void, n_cmd_show: i32) -> i32;
}

struct TrayCallbacks {
    on_toggle: Box<dyn Fn() + Send + Sync>,
    on_exit: Box<dyn Fn() + Send + Sync>,
    get_profiles: Box<dyn Fn() -> (u8, [String; 3]) + Send + Sync>,
    on_select_profile: Box<dyn Fn(u8) + Send + Sync>,
}

static TRAY_CALLBACKS: OnceLock<TrayCallbacks> = OnceLock::new();
static TRAY_LANG: AtomicU8 = AtomicU8::new(0);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn hide_main_window() {
    let title = wide("Autoclicker");
    unsafe {
        let hwnd = FindWindowW(null(), title.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

pub fn show_main_window() {
    let title = wide("Autoclicker");
    unsafe {
        let hwnd = FindWindowW(null(), title.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_SHOW);
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
}

unsafe fn remove_tray_icon(hwnd: *mut c_void) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cb_size = size_of::<NOTIFYICONDATAW>() as u32;
    nid.h_wnd = hwnd;
    nid.u_id = 1;
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: *mut c_void,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_TRAY_REMOVE {
        remove_tray_icon(hwnd);
        return 0;
    }

    if msg == WM_TRAY_CALLBACK {
        match lparam {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                show_main_window();
                return 0;
            }
            WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                if !menu.is_null() {
                    let lang = Language::from_u8(TRAY_LANG.load(Ordering::Relaxed));
                    let (t_show, t_toggle, t_exit) = match lang {
                        Language::En => ("Show window", "Start / Stop", "Exit"),
                        Language::Pl => ("Pokaż okno", "Start / Stop", "Zamknij"),
                    };
                    let s_show = wide(t_show);
                    let s_toggle = wide(t_toggle);
                    let s_exit = wide(t_exit);
                    AppendMenuW(menu, MF_STRING, CMD_SHOW, s_show.as_ptr());
                    AppendMenuW(menu, MF_STRING, CMD_TOGGLE, s_toggle.as_ptr());
                    if let Some(cb) = TRAY_CALLBACKS.get() {
                        let (active_idx, names) = (cb.get_profiles)();
                        AppendMenuW(menu, MF_SEPARATOR, 0, null());
                        for (i, name) in names.iter().enumerate() {
                            let flags = if active_idx as usize == i {
                                MF_STRING | MF_CHECKED
                            } else {
                                MF_STRING
                            };
                            let label = wide(name);
                            AppendMenuW(menu, flags, CMD_PROFILE_0 + i, label.as_ptr());
                        }
                    }
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                    AppendMenuW(menu, MF_STRING, CMD_EXIT, s_exit.as_ptr());

                    let mut pt = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    SetForegroundWindow(hwnd);
                    TrackPopupMenu(
                        menu,
                        TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                        pt.x,
                        pt.y,
                        0,
                        hwnd,
                        null(),
                    );
                    DestroyMenu(menu);
                }
                return 0;
            }
            _ => {}
        }
    }

    if msg == WM_COMMAND {
        let cmd = wparam & 0xFFFF;
        match cmd {
            CMD_SHOW => {
                show_main_window();
                return 0;
            }
            CMD_TOGGLE => {
                if let Some(cb) = TRAY_CALLBACKS.get() {
                    (cb.on_toggle)();
                }
                return 0;
            }
            CMD_PROFILE_0..=CMD_PROFILE_2 => {
                let idx = (cmd - CMD_PROFILE_0) as u8;
                if let Some(cb) = TRAY_CALLBACKS.get() {
                    (cb.on_select_profile)(idx);
                }
                return 0;
            }
            CMD_EXIT => {
                remove_tray_icon(hwnd);
                if let Some(cb) = TRAY_CALLBACKS.get() {
                    (cb.on_exit)();
                }
                std::process::exit(0);
            }
            _ => {}
        }
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[derive(Clone)]
pub struct TrayHandle {
    hwnd: Arc<AtomicUsize>,
}

impl TrayHandle {
    pub fn spawn<F1, F2, F3, F4>(
        initial_lang: Language,
        on_toggle: F1,
        on_exit: F2,
        get_profiles: F3,
        on_select_profile: F4,
    ) -> Self
    where
        F1: Fn() + Send + Sync + 'static,
        F2: Fn() + Send + Sync + 'static,
        F3: Fn() -> (u8, [String; 3]) + Send + Sync + 'static,
        F4: Fn(u8) + Send + Sync + 'static,
    {
        TRAY_LANG.store(initial_lang.to_u8(), Ordering::Relaxed);
        let _ = TRAY_CALLBACKS.set(TrayCallbacks {
            on_toggle: Box::new(on_toggle),
            on_exit: Box::new(on_exit),
            get_profiles: Box::new(get_profiles),
            on_select_profile: Box::new(on_select_profile),
        });

        let hwnd_arc = Arc::new(AtomicUsize::new(0));
        let hwnd_for_thread = Arc::clone(&hwnd_arc);

        thread::spawn(move || unsafe {
            let hinstance = GetModuleHandleW(null());
            let class_name = wide("AutoclickerTrayClass");

            let wc = WNDCLASSEXW {
                cb_size: size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfn_wnd_proc: tray_wnd_proc,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinstance,
                h_icon: null_mut(),
                h_cursor: null_mut(),
                hbr_background: null_mut(),
                lpsz_menu_name: null(),
                lpsz_class_name: class_name.as_ptr(),
                h_icon_sm: null_mut(),
            };
            RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            );
            if hwnd.is_null() {
                return;
            }

            let mut hicon = LoadImageW(
                hinstance,
                1 as *const u16,
                IMAGE_ICON,
                16,
                16,
                LR_DEFAULTCOLOR,
            );
            if hicon.is_null() {
                hicon = LoadIconW(null_mut(), IDI_APPLICATION);
            }

            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cb_size = size_of::<NOTIFYICONDATAW>() as u32;
            nid.h_wnd = hwnd;
            nid.u_id = 1;
            nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.u_callback_message = WM_TRAY_CALLBACK;
            nid.h_icon = hicon;

            let tip = wide("Autoclicker");
            let len = tip.len().min(nid.sz_tip.len());
            nid.sz_tip[..len].copy_from_slice(&tip[..len]);

            Shell_NotifyIconW(NIM_ADD, &nid);
            hwnd_for_thread.store(hwnd as usize, Ordering::Release);

            let mut msg = MSG {
                hwnd: null_mut(),
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt: POINT { x: 0, y: 0 },
            };
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
        });

        Self { hwnd: hwnd_arc }
    }

    pub fn set_language(&self, lang: Language) {
        TRAY_LANG.store(lang.to_u8(), Ordering::Relaxed);
    }

    pub fn remove(&self) {
        let hwnd = self.hwnd.load(Ordering::Acquire) as *mut c_void;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_TRAY_REMOVE, 0, 0);
            }
        }
    }
}
