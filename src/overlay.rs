use crate::config::{Language, OverlayPosition, Theme};
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_LAYERED: u32 = 0x0008_0000;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_SHOWWINDOW: u32 = 0x0040;
const SWP_NOOWNERZORDER: u32 = 0x0200;
const HWND_TOPMOST: *mut c_void = (-1_isize) as *mut c_void;

const WM_MOUSEACTIVATE: u32 = 0x0021;
const WM_TIMER: u32 = 0x0113;
const MA_NOACTIVATE: isize = 3;

const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;

const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;

const AC_SRC_OVER: u8 = 0x00;
const AC_SRC_ALPHA: u8 = 0x01;
const ULW_ALPHA: u32 = 0x0000_0002;

const WM_APP_SET_VISIBLE: u32 = 0x8001;
const WM_APP_SET_OPACITY: u32 = 0x8002;
const WM_APP_SET_POSITION: u32 = 0x8003;
const WM_APP_SET_LANGUAGE: u32 = 0x8004;
const WM_APP_SET_THEME: u32 = 0x8005;
const WM_APP_SET_PAUSED: u32 = 0x8006;
const FADE_TIMER_ID: usize = 1;
const FADE_INTERVAL_MS: u32 = 15;
const FADE_STEP: i32 = 28;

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
struct SIZE {
    cx: i32,
    cy: i32,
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

#[repr(C)]
struct BLENDFUNCTION {
    blend_op: u8,
    blend_flags: u8,
    source_constant_alpha: u8,
    alpha_format: u8,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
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
    fn SetWindowPos(
        hwnd: *mut c_void,
        hwnd_insert_after: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        u_flags: u32,
    ) -> i32;
    fn SetTimer(
        hwnd: *mut c_void,
        n_id_event: usize,
        u_elapse: u32,
        lp_timer_func: *const c_void,
    ) -> usize;
    fn KillTimer(hwnd: *mut c_void, u_id_event: usize) -> i32;
    fn GetSystemMetrics(n_index: i32) -> i32;
    fn GetDC(hwnd: *mut c_void) -> *mut c_void;
    fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    fn GetDpiForSystem() -> u32;
    fn UpdateLayeredWindow(
        hwnd: *mut c_void,
        hdc_dst: *mut c_void,
        ppt_dst: *const POINT,
        psize: *const SIZE,
        hdc_src: *mut c_void,
        ppt_src: *const POINT,
        cr_key: u32,
        pblend: *const BLENDFUNCTION,
        dw_flags: u32,
    ) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    fn DeleteDC(hdc: *mut c_void) -> i32;
    fn CreateDIBSection(
        hdc: *mut c_void,
        pbmi: *const BITMAPINFO,
        usage: u32,
        ppv_bits: *mut *mut c_void,
        h_section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;
    fn SelectObject(hdc: *mut c_void, h: *mut c_void) -> *mut c_void;
    fn DeleteObject(ho: *mut c_void) -> i32;
}

struct OverlayAnimState {
    visible: bool,
    paused: bool,
    current_alpha: i32,
    max_alpha: i32,
    timer_active: bool,
    width: i32,
    height: i32,
    scale: f32,
    position: OverlayPosition,
    language: Language,
    theme: Theme,
}

thread_local! {
    static ANIM_STATE: RefCell<OverlayAnimState> = const {
        RefCell::new(OverlayAnimState {
            visible: false,
            paused: false,
            current_alpha: 0,
            max_alpha: 255,
            timer_active: false,
            width: 120,
            height: 36,
            scale: 1.0,
            position: OverlayPosition::RightCenter,
            language: Language::En,
            theme: Theme::Oled,
        })
    };
}

fn overlay_text(lang: Language, paused: bool) -> &'static str {
    match (lang, paused) {
        (Language::En, false) => "ACTIVATED",
        (Language::En, true) => "PAUSED",
        (Language::Pl, false) => "AKTYWOWANY",
        (Language::Pl, true) => "WSTRZYMANY",
    }
}

unsafe fn set_layered_alpha(hwnd: *mut c_void, alpha: u8) {
    let blend = BLENDFUNCTION {
        blend_op: AC_SRC_OVER,
        blend_flags: 0,
        source_constant_alpha: alpha,
        alpha_format: AC_SRC_ALPHA,
    };
    UpdateLayeredWindow(
        hwnd,
        null_mut(),
        null(),
        null(),
        null_mut(),
        null(),
        0,
        &blend,
        ULW_ALPHA,
    );
}

unsafe fn compute_overlay_pos(
    pos: OverlayPosition,
    width: i32,
    height: i32,
    scale: f32,
) -> (i32, i32) {
    let screen_w = GetSystemMetrics(SM_CXSCREEN);
    let screen_h = GetSystemMetrics(SM_CYSCREEN);
    let margin_x = (22.0 * scale).round() as i32;
    let margin_top = (22.0 * scale).round() as i32;
    let margin_bottom = (64.0 * scale).round() as i32;

    match pos {
        OverlayPosition::RightCenter => (screen_w - width - margin_x, (screen_h - height) / 2),
        OverlayPosition::LeftCenter => (margin_x, (screen_h - height) / 2),
        OverlayPosition::TopRight => (screen_w - width - margin_x, margin_top),
        OverlayPosition::TopLeft => (margin_x, margin_top),
        OverlayPosition::BottomRight => {
            (screen_w - width - margin_x, screen_h - height - margin_bottom)
        }
        OverlayPosition::BottomLeft => (margin_x, screen_h - height - margin_bottom),
    }
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w * 0.5).min(h * 0.5);
    let k = 0.552_284_8 * r;
    let x2 = x + w;
    let y2 = y + h;

    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x2 - r, y);
    pb.cubic_to(x2 - r + k, y, x2, y + r - k, x2, y + r);
    pb.line_to(x2, y2 - r);
    pb.cubic_to(x2, y2 - r + k, x2 - r + k, y2, x2 - r, y2);
    pb.line_to(x + r, y2);
    pb.cubic_to(x + r - k, y2, x, y2 - r + k, x, y2 - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn load_system_bold_font() -> Option<FontVec> {
    let candidates = [
        r"C:\Windows\Fonts\segoeuib.ttf",
        r"C:\Windows\Fonts\arialbd.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(font) = FontVec::try_from_vec(bytes) {
                return Some(font);
            }
        }
    }
    None
}

fn blend_text_pixel(pixmap: &mut Pixmap, px: i32, py: i32, r: u8, g: u8, b: u8, coverage: f32) {
    if px < 0 || py < 0 || px >= pixmap.width() as i32 || py >= pixmap.height() as i32 {
        return;
    }
    let sa = coverage.clamp(0.0, 1.0);
    if sa <= 0.001 {
        return;
    }

    let idx = ((py as u32 * pixmap.width() + px as u32) * 4) as usize;
    let data = pixmap.data_mut();

    let dr = data[idx] as f32 / 255.0;
    let dg = data[idx + 1] as f32 / 255.0;
    let db = data[idx + 2] as f32 / 255.0;
    let da = data[idx + 3] as f32 / 255.0;

    let sr = (r as f32 / 255.0) * sa;
    let sg = (g as f32 / 255.0) * sa;
    let sb = (b as f32 / 255.0) * sa;

    let inv = 1.0 - sa;
    data[idx] = ((sr + dr * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
    data[idx + 1] = ((sg + dg * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
    data[idx + 2] = ((sb + db * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
    data[idx + 3] = ((sa + da * inv).clamp(0.0, 1.0) * 255.0).round() as u8;
}

fn render_overlay_bgra(
    scale: f32,
    lang: Language,
    theme: Theme,
    paused: bool,
) -> (u32, u32, Vec<u8>) {
    let text = overlay_text(lang, paused);
    let font = load_system_bold_font();
    let px_scale = PxScale::from(16.0 * scale);
    let height = (36.0 * scale).round() as u32;

    let mut glyphs = Vec::new();
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;

    if let Some(ref f) = font {
        let scaled = f.as_scaled(px_scale);
        let mut cursor_x = 0.0_f32;
        let mut prev_id = None;

        for ch in text.chars() {
            let id = f.glyph_id(ch);
            if let Some(prev) = prev_id {
                cursor_x += scaled.kern(prev, id);
            }
            let glyph = id.with_scale_and_position(px_scale, ab_glyph::point(cursor_x, 0.0));
            if let Some(outlined) = f.outline_glyph(glyph.clone()) {
                let bb = outlined.px_bounds();
                min_x = min_x.min(bb.min.x);
                max_x = max_x.max(bb.max.x);
                min_y = min_y.min(bb.min.y);
                max_y = max_y.max(bb.max.y);
            }
            glyphs.push(glyph);
            cursor_x += scaled.h_advance(id) + 0.35 * scale;
            prev_id = Some(id);
        }
    }

    let text_w = if max_x > min_x {
        max_x - min_x
    } else {
        80.0 * scale
    };
    let text_h = if max_y > min_y { max_y - min_y } else { 0.0 };

    let pad_left = 13.0 * scale;
    let dot_r_outer = 6.2 * scale;
    let dot_cx = pad_left + dot_r_outer;
    let gap = 8.0 * scale;
    let text_start_x = dot_cx + dot_r_outer + gap - if min_x < f32::MAX { min_x } else { 0.0 };
    let pad_right = 14.0 * scale;
    let width = (dot_cx + dot_r_outer + gap + text_w + pad_right).ceil() as u32;

    let mut pixmap = Pixmap::new(width, height).expect("Failed to create Pixmap");

    let w = width as f32;
    let h = height as f32;
    let inset = 1.0 * scale;
    let radius = 12.0 * scale;

    if let Some(bg_path) =
        rounded_rect_path(inset, inset, w - inset * 2.0, h - inset * 2.0, radius)
    {
        let (bg_col, border_col) = match theme {
            Theme::Oled => (
                Color::from_rgba8(0, 0, 0, 255),
                Color::from_rgba8(44, 46, 52, 255),
            ),
            Theme::Dark => (
                Color::from_rgba8(15, 16, 19, 240),
                Color::from_rgba8(56, 59, 66, 255),
            ),
        };
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color(bg_col);
        pixmap.fill_path(&bg_path, &paint, FillRule::Winding, Transform::identity(), None);

        let mut border_paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        border_paint.set_color(border_col);
        let stroke = Stroke {
            width: 1.5 * scale,
            ..Default::default()
        };
        pixmap.stroke_path(&bg_path, &border_paint, &stroke, Transform::identity(), None);
    }

    let dot_cy = h * 0.5;
    let (dr, dg, db, tr, tg, tb) = if paused {
        (245, 198, 92, 248, 232, 192)
    } else {
        (46, 204, 113, 236, 246, 241)
    };
    let glow_layers = [
        (6.2 * scale, Color::from_rgba8(dr, dg, db, 45)),
        (4.5 * scale, Color::from_rgba8(dr, dg, db, 95)),
        (3.2 * scale, Color::from_rgba8(dr, dg, db, 255)),
    ];
    for (r, color) in glow_layers {
        if let Some(circle) = PathBuilder::from_circle(dot_cx, dot_cy, r) {
            let mut paint = Paint {
                anti_alias: true,
                ..Default::default()
            };
            paint.set_color(color);
            pixmap.fill_path(&circle, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    if let Some(ref f) = font {
        let baseline_y = (h - text_h) * 0.5 - min_y;
        for mut g in glyphs {
            g.position.x += text_start_x;
            g.position.y += baseline_y;
            if let Some(outlined) = f.outline_glyph(g) {
                let bb = outlined.px_bounds();
                let ox = bb.min.x.floor() as i32;
                let oy = bb.min.y.floor() as i32;
                outlined.draw(|gx, gy, cov| {
                    blend_text_pixel(
                        &mut pixmap,
                        ox + gx as i32,
                        oy + gy as i32,
                        tr,
                        tg,
                        tb,
                        cov,
                    );
                });
            }
        }
    }

    let mut bgra = pixmap.take();
    for chunk in bgra.chunks_exact_mut(4) {
        chunk.swap(0, 2);
    }
    (width, height, bgra)
}

unsafe fn upload_overlay_surface(
    hwnd: *mut c_void,
    scale: f32,
    pos: OverlayPosition,
    lang: Language,
    theme: Theme,
    paused: bool,
    alpha: u8,
) -> (i32, i32) {
    let (width, height, bgra) = render_overlay_bgra(scale, lang, theme, paused);
    let (pos_x, pos_y) = compute_overlay_pos(pos, width as i32, height as i32, scale);

    let screen_dc = GetDC(null_mut());
    let mem_dc = CreateCompatibleDC(screen_dc);

    let bmi = BITMAPINFO {
        bmi_header: BITMAPINFOHEADER {
            bi_size: size_of::<BITMAPINFOHEADER>() as u32,
            bi_width: width as i32,
            bi_height: -(height as i32),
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

    let mut bits_ptr: *mut c_void = null_mut();
    let hbitmap = CreateDIBSection(
        screen_dc,
        &bmi,
        DIB_RGB_COLORS,
        &mut bits_ptr,
        null_mut(),
        0,
    );

    if !hbitmap.is_null() && !bits_ptr.is_null() {
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits_ptr as *mut u8, bgra.len());
        let old_obj = SelectObject(mem_dc, hbitmap);

        let pt_dst = POINT { x: pos_x, y: pos_y };
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            blend_op: AC_SRC_OVER,
            blend_flags: 0,
            source_constant_alpha: alpha,
            alpha_format: AC_SRC_ALPHA,
        };

        UpdateLayeredWindow(
            hwnd,
            screen_dc,
            &pt_dst,
            &size,
            mem_dc,
            &pt_src,
            0,
            &blend,
            ULW_ALPHA,
        );

        SelectObject(mem_dc, old_obj);
        DeleteObject(hbitmap);
    }

    DeleteDC(mem_dc);
    ReleaseDC(null_mut(), screen_dc);

    (width as i32, height as i32)
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: *mut c_void,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE;
    }

    match msg {
        WM_APP_SET_VISIBLE => {
            ANIM_STATE.with(|cell| {
                let mut st = cell.borrow_mut();
                st.visible = wparam != 0;
                let target = if st.visible { st.max_alpha } else { 0 };
                if st.current_alpha != target && !st.timer_active {
                    SetTimer(hwnd, FADE_TIMER_ID, FADE_INTERVAL_MS, null());
                    st.timer_active = true;
                }
            });
            return 0;
        }
        WM_APP_SET_OPACITY => {
            ANIM_STATE.with(|cell| {
                let mut st = cell.borrow_mut();
                st.max_alpha = (wparam as i32).clamp(64, 255);
                let target = if st.visible { st.max_alpha } else { 0 };
                if st.visible && !st.timer_active {
                    st.current_alpha = target;
                    set_layered_alpha(hwnd, target as u8);
                } else if st.current_alpha != target && !st.timer_active {
                    SetTimer(hwnd, FADE_TIMER_ID, FADE_INTERVAL_MS, null());
                    st.timer_active = true;
                }
            });
            return 0;
        }
        WM_APP_SET_POSITION => {
            let pos = OverlayPosition::from_u8(wparam as u8);
            let (x, y) = ANIM_STATE.with(|cell| {
                let mut st = cell.borrow_mut();
                st.position = pos;
                compute_overlay_pos(pos, st.width, st.height, st.scale)
            });
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
            return 0;
        }
        WM_APP_SET_LANGUAGE => {
            let lang = Language::from_u8(wparam as u8);
            let (scale, pos, theme, paused, alpha) = ANIM_STATE.with(|cell| {
                let mut st = cell.borrow_mut();
                st.language = lang;
                (st.scale, st.position, st.theme, st.paused, st.current_alpha as u8)
            });
            let (w, h) = upload_overlay_surface(hwnd, scale, pos, lang, theme, paused, alpha);
            ANIM_STATE.with(|cell| {
                let mut st = cell.borrow_mut();
                st.width = w;
                st.height = h;
            });
            return 0;
        }
        WM_APP_SET_THEME => {
            let theme = Theme::from_u8(wparam as u8);
            let (scale, pos, lang, paused, alpha) = ANIM_STATE.with(|cell| {
                let mut st = cell.borrow_mut();
                st.theme = theme;
                (st.scale, st.position, st.language, st.paused, st.current_alpha as u8)
            });
            let (w, h) = upload_overlay_surface(hwnd, scale, pos, lang, theme, paused, alpha);
            ANIM_STATE.with(|cell| {
                let mut st = cell.borrow_mut();
                st.width = w;
                st.height = h;
            });
            return 0;
        }
        WM_APP_SET_PAUSED => {
            let paused = wparam != 0;
            let changed = ANIM_STATE.with(|cell| {
                let mut st = cell.borrow_mut();
                if st.paused == paused {
                    None
                } else {
                    st.paused = paused;
                    Some((st.scale, st.position, st.language, st.theme, st.current_alpha as u8))
                }
            });
            if let Some((scale, pos, lang, theme, alpha)) = changed {
                let (w, h) = upload_overlay_surface(hwnd, scale, pos, lang, theme, paused, alpha);
                ANIM_STATE.with(|cell| {
                    let mut st = cell.borrow_mut();
                    st.width = w;
                    st.height = h;
                });
            }
            return 0;
        }
        WM_TIMER if wparam == FADE_TIMER_ID => {
            ANIM_STATE.with(|cell| {
                let mut st = cell.borrow_mut();
                let target = if st.visible { st.max_alpha } else { 0 };
                if st.current_alpha < target {
                    st.current_alpha = (st.current_alpha + FADE_STEP).min(target);
                } else if st.current_alpha > target {
                    st.current_alpha = (st.current_alpha - FADE_STEP).max(target);
                }
                set_layered_alpha(hwnd, st.current_alpha as u8);

                if st.current_alpha == target {
                    KillTimer(hwnd, FADE_TIMER_ID);
                    st.timer_active = false;
                }
            });
            return 0;
        }
        _ => {}
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[derive(Clone)]
pub struct OverlayHandle {
    hwnd: Arc<AtomicUsize>,
}

impl OverlayHandle {
    pub fn spawn(
        initial_position: OverlayPosition,
        initial_opacity: f32,
        initial_lang: Language,
        initial_theme: Theme,
    ) -> Self {
        let hwnd_arc = Arc::new(AtomicUsize::new(0));
        let hwnd_for_thread = Arc::clone(&hwnd_arc);

        thread::spawn(move || unsafe {
            let hinstance = GetModuleHandleW(null());
            let class_name: Vec<u16> = "AutoclickerLayeredOverlayClass\0".encode_utf16().collect();
            let title: Vec<u16> = "AutoclickerStatusOverlay\0".encode_utf16().collect();

            let wc = WNDCLASSEXW {
                cb_size: size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfn_wnd_proc: overlay_wnd_proc,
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

            let dpi = GetDpiForSystem();
            let scale = if dpi >= 96 { dpi as f32 / 96.0 } else { 1.0 };
            let max_alpha = (initial_opacity.clamp(0.25, 1.0) * 255.0).round() as i32;

            let ex_style = WS_EX_LAYERED
                | WS_EX_TOPMOST
                | WS_EX_TRANSPARENT
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE;

            let hwnd = CreateWindowExW(
                ex_style,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            );

            if hwnd.is_null() {
                return;
            }

            let (w, h) = upload_overlay_surface(
                hwnd,
                scale,
                initial_position,
                initial_lang,
                initial_theme,
                false,
                0,
            );

            ANIM_STATE.with(|cell| {
                let mut st = cell.borrow_mut();
                st.max_alpha = max_alpha;
                st.width = w;
                st.height = h;
                st.scale = scale;
                st.position = initial_position;
                st.language = initial_lang;
                st.theme = initial_theme;
            });

            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE
                    | SWP_NOSIZE
                    | SWP_NOACTIVATE
                    | SWP_NOOWNERZORDER
                    | SWP_SHOWWINDOW,
            );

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

    pub fn set_visible(&self, visible: bool) {
        let hwnd = self.hwnd.load(Ordering::Acquire) as *mut c_void;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_SET_VISIBLE, visible as usize, 0);
            }
        }
    }

    pub fn set_opacity(&self, opacity: f32) {
        let hwnd = self.hwnd.load(Ordering::Acquire) as *mut c_void;
        if !hwnd.is_null() {
            let alpha = (opacity.clamp(0.25, 1.0) * 255.0).round() as usize;
            unsafe {
                PostMessageW(hwnd, WM_APP_SET_OPACITY, alpha, 0);
            }
        }
    }

    pub fn set_position(&self, position: OverlayPosition) {
        let hwnd = self.hwnd.load(Ordering::Acquire) as *mut c_void;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_SET_POSITION, position.to_u8() as usize, 0);
            }
        }
    }

    pub fn set_language(&self, lang: Language) {
        let hwnd = self.hwnd.load(Ordering::Acquire) as *mut c_void;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_SET_LANGUAGE, lang.to_u8() as usize, 0);
            }
        }
    }

    pub fn set_theme(&self, theme: Theme) {
        let hwnd = self.hwnd.load(Ordering::Acquire) as *mut c_void;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_SET_THEME, theme.to_u8() as usize, 0);
            }
        }
    }

    pub fn set_paused(&self, paused: bool) {
        let hwnd = self.hwnd.load(Ordering::Acquire) as *mut c_void;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_SET_PAUSED, paused as usize, 0);
            }
        }
    }
}
