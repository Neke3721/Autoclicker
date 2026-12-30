use crate::config::{ClickButton, Language};
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

const GENERIC_READ: u32 = 0x8000_0000;
const FILE_SHARE_READ: u32 = 0x0000_0001;
const FILE_SHARE_WRITE: u32 = 0x0000_0002;
const FILE_SHARE_DELETE: u32 = 0x0000_0004;
const OPEN_EXISTING: u32 = 3;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
const PAGE_READONLY: u32 = 0x02;
const FILE_MAP_READ: u32 = 0x0004;
const INVALID_HANDLE_VALUE: *mut c_void = (-1_isize) as *mut c_void;

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(
        lp_file_name: *const u16,
        dw_desired_access: u32,
        dw_share_mode: u32,
        lp_security_attributes: *const c_void,
        dw_creation_disposition: u32,
        dw_flags_and_attributes: u32,
        h_template_file: *mut c_void,
    ) -> *mut c_void;
    fn GetFileSizeEx(h_file: *mut c_void, lp_file_size: *mut i64) -> i32;
    fn CreateFileMappingW(
        h_file: *mut c_void,
        lp_file_mapping_attributes: *const c_void,
        fl_protect: u32,
        dw_maximum_size_high: u32,
        dw_maximum_size_low: u32,
        lp_name: *const u16,
    ) -> *mut c_void;
    fn MapViewOfFile(
        h_file_mapping_object: *mut c_void,
        dw_desired_access: u32,
        dw_file_offset_high: u32,
        dw_file_offset_low: u32,
        dw_number_of_bytes_to_map: usize,
    ) -> *mut c_void;
    fn CloseHandle(h_object: *mut c_void) -> i32;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn cx(self) -> f32 {
        self.x + self.w * 0.5
    }

    pub fn cy(self) -> f32 {
        self.y + self.h * 0.5
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub fn inset(self, d: f32) -> Self {
        Self {
            x: self.x + d,
            y: self.y + d,
            w: (self.w - 2.0 * d).max(0.0),
            h: (self.h - 2.0 * d).max(0.0),
        }
    }
}

static FONT_REGULAR: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
static FONT_SEMIBOLD: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
static FONT_OVERLAY_BOLD: OnceLock<Option<FontRef<'static>>> = OnceLock::new();

fn map_file_readonly_static(path: &str) -> Option<&'static [u8]> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hfile = CreateFileW(
            wide.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        );
        if hfile.is_null() || hfile == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut size: i64 = 0;
        let ok = GetFileSizeEx(hfile, &mut size);
        if ok == 0 || size <= 0 || size > 64 * 1024 * 1024 {
            CloseHandle(hfile);
            return None;
        }
        let hmap = CreateFileMappingW(hfile, null(), PAGE_READONLY, 0, 0, null());
        CloseHandle(hfile);
        if hmap.is_null() {
            return None;
        }
        let ptr = MapViewOfFile(hmap, FILE_MAP_READ, 0, 0, 0);
        CloseHandle(hmap);
        if ptr.is_null() {
            return None;
        }
        Some(std::slice::from_raw_parts(ptr as *const u8, size as usize))
    }
}

fn load_mapped_font(paths: &[&str]) -> Option<FontRef<'static>> {
    for p in paths {
        if let Some(bytes) = map_file_readonly_static(p) {
            if let Ok(font) = FontRef::try_from_slice(bytes) {
                return Some(font);
            }
        }
    }
    None
}

pub fn load_overlay_bold_font() -> Option<FontRef<'static>> {
    FONT_OVERLAY_BOLD
        .get_or_init(|| {
            load_mapped_font(&[
                r"C:\Windows\Fonts\segoeuib.ttf",
                r"C:\Windows\Fonts\arialbd.ttf",
                r"C:\Windows\Fonts\segoeui.ttf",
            ])
        })
        .clone()
}

#[derive(Clone)]
pub struct Fonts {
    pub regular: Option<FontRef<'static>>,
    pub bold: Option<FontRef<'static>>,
}

impl Fonts {
    pub fn load() -> Self {
        let regular = FONT_REGULAR
            .get_or_init(|| {
                load_mapped_font(&[
                    r"C:\Windows\Fonts\segoeui.ttf",
                    r"C:\Windows\Fonts\arial.ttf",
                ])
            })
            .clone();
        let bold = FONT_SEMIBOLD
            .get_or_init(|| {
                load_mapped_font(&[
                    r"C:\Windows\Fonts\seguisb.ttf",
                    r"C:\Windows\Fonts\segoeuib.ttf",
                    r"C:\Windows\Fonts\arialbd.ttf",
                    r"C:\Windows\Fonts\segoeui.ttf",
                ])
            })
            .clone();
        Self { regular, bold }
    }

    pub fn pick(&self, bold: bool) -> Option<&FontRef<'static>> {
        if bold {
            self.bold.as_ref().or(self.regular.as_ref())
        } else {
            self.regular.as_ref().or(self.bold.as_ref())
        }
    }
}

pub struct Canvas {
    pub pixmap: Pixmap,
    pub scale: f32,
}

impl Canvas {
    pub fn new(width_px: u32, height_px: u32, scale: f32) -> Self {
        let w = width_px.max(1);
        let h = height_px.max(1);
        Self {
            pixmap: Pixmap::new(w, h).expect("Failed to allocate canvas"),
            scale,
        }
    }

    pub fn clear(&mut self, color: Color) {
        self.pixmap.fill(color);
    }

    fn s(&self, v: f32) -> f32 {
        v * self.scale
    }

    pub fn fill_rounded_rect(&mut self, r: Rect, radius: f32, color: Color) {
        let Some(path) = rounded_rect_path(
            self.s(r.x),
            self.s(r.y),
            self.s(r.w),
            self.s(r.h),
            self.s(radius),
        ) else {
            return;
        };
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color(color);
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    pub fn stroke_rounded_rect(&mut self, r: Rect, radius: f32, width: f32, color: Color) {
        let half = width * 0.5;
        let ir = r.inset(half);
        let Some(path) = rounded_rect_path(
            self.s(ir.x),
            self.s(ir.y),
            self.s(ir.w),
            self.s(ir.h),
            self.s((radius - half).max(0.0)),
        ) else {
            return;
        };
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color(color);
        let stroke = Stroke {
            width: self.s(width),
            ..Default::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    pub fn rounded_box(
        &mut self,
        r: Rect,
        radius: f32,
        fill: Color,
        border_width: f32,
        border_color: Color,
    ) {
        self.fill_rounded_rect(r, radius, fill);
        if border_width > 0.0 {
            self.stroke_rounded_rect(r, radius, border_width, border_color);
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: Color) {
        let Some(path) = PathBuilder::from_circle(self.s(cx), self.s(cy), self.s(radius)) else {
            return;
        };
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color(color);
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    pub fn stroke_circle(&mut self, cx: f32, cy: f32, radius: f32, width: f32, color: Color) {
        let Some(path) = PathBuilder::from_circle(self.s(cx), self.s(cy), self.s(radius)) else {
            return;
        };
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color(color);
        let stroke = Stroke {
            width: self.s(width),
            ..Default::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    pub fn draw_line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Color) {
        let mut pb = PathBuilder::new();
        pb.move_to(self.s(x1), self.s(y1));
        pb.line_to(self.s(x2), self.s(y2));
        let Some(path) = pb.finish() else {
            return;
        };
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color(color);
        let stroke = Stroke {
            width: self.s(width),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    pub fn draw_checkmark(&mut self, r: Rect, color: Color) {
        let mut pb = PathBuilder::new();
        pb.move_to(self.s(r.x + r.w * 0.22), self.s(r.y + r.h * 0.52));
        pb.line_to(self.s(r.x + r.w * 0.43), self.s(r.y + r.h * 0.74));
        pb.line_to(self.s(r.x + r.w * 0.78), self.s(r.y + r.h * 0.28));
        let Some(path) = pb.finish() else {
            return;
        };
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color(color);
        let stroke = Stroke {
            width: self.s(1.8),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    pub fn draw_chevron_down(&mut self, cx: f32, cy: f32, size: f32, color: Color) {
        let mut pb = PathBuilder::new();
        pb.move_to(self.s(cx - size), self.s(cy - size * 0.45));
        pb.line_to(self.s(cx), self.s(cy + size * 0.55));
        pb.line_to(self.s(cx + size), self.s(cy - size * 0.45));
        let Some(path) = pb.finish() else {
            return;
        };
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color(color);
        let stroke = Stroke {
            width: self.s(1.4),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    pub fn draw_mouse_icon(
        &mut self,
        cx: f32,
        cy: f32,
        button: ClickButton,
        selected: bool,
        hovered: bool,
    ) {
        let w = 13.0;
        let h = 19.0;
        let x = cx - w * 0.5;
        let y = cy - h * 0.5;
        let r: f32 = 6.2;
        let split_y = y + 8.8;

        let outline = if selected || hovered {
            Color::from_rgba8(215, 220, 230, 255)
        } else {
            Color::from_rgba8(130, 136, 148, 255)
        };
        let divider = if selected || hovered {
            Color::from_rgba8(140, 146, 158, 255)
        } else {
            Color::from_rgba8(88, 94, 106, 255)
        };
        let highlight = if selected || hovered {
            Color::from_rgba8(250, 252, 255, 255)
        } else {
            Color::from_rgba8(224, 228, 236, 255)
        };

        let inset = 1.2;
        let ir = (r - inset).max(1.0);
        let k = 0.552_284_8 * ir;

        match button {
            ClickButton::Left => {
                let lx = x + inset;
                let ty = y + inset;
                let rx = cx - 0.5;
                let by = split_y - 0.5;
                let mut pb = PathBuilder::new();
                pb.move_to(self.s(rx), self.s(ty));
                pb.line_to(self.s(lx + ir), self.s(ty));
                pb.cubic_to(
                    self.s(lx + ir - k),
                    self.s(ty),
                    self.s(lx),
                    self.s(ty + ir - k),
                    self.s(lx),
                    self.s(ty + ir),
                );
                pb.line_to(self.s(lx), self.s(by));
                pb.line_to(self.s(rx), self.s(by));
                pb.close();
                if let Some(path) = pb.finish() {
                    let mut paint = Paint {
                        anti_alias: true,
                        ..Default::default()
                    };
                    paint.set_color(highlight);
                    self.pixmap.fill_path(
                        &path,
                        &paint,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
            ClickButton::Right => {
                let lx = cx + 0.5;
                let ty = y + inset;
                let rx = x + w - inset;
                let by = split_y - 0.5;
                let mut pb = PathBuilder::new();
                pb.move_to(self.s(lx), self.s(ty));
                pb.line_to(self.s(rx - ir), self.s(ty));
                pb.cubic_to(
                    self.s(rx - ir + k),
                    self.s(ty),
                    self.s(rx),
                    self.s(ty + ir - k),
                    self.s(rx),
                    self.s(ty + ir),
                );
                pb.line_to(self.s(rx), self.s(by));
                pb.line_to(self.s(lx), self.s(by));
                pb.close();
                if let Some(path) = pb.finish() {
                    let mut paint = Paint {
                        anti_alias: true,
                        ..Default::default()
                    };
                    paint.set_color(highlight);
                    self.pixmap.fill_path(
                        &path,
                        &paint,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
            ClickButton::Middle | ClickButton::Keyboard => {}
        }

        self.draw_line(x + 1.0, split_y, x + w - 1.0, split_y, 1.0, divider);
        self.draw_line(cx, y + 1.0, cx, split_y, 1.0, divider);

        if button == ClickButton::Middle {
            self.fill_rounded_rect(Rect::new(cx - 1.8, y + 2.6, 3.6, 5.4), 1.8, highlight);
        } else {
            self.fill_rounded_rect(Rect::new(cx - 1.1, y + 3.2, 2.2, 4.0), 1.1, divider);
        }

        self.stroke_rounded_rect(Rect::new(x, y, w, h), r, 1.25, outline);
    }

    pub fn draw_keyboard_icon(&mut self, cx: f32, cy: f32, selected: bool, hovered: bool) {
        let w = 20.0;
        let h = 13.0;
        let x = cx - w * 0.5;
        let y = cy - h * 0.5;
        let outline = if selected || hovered {
            Color::from_rgba8(232, 236, 242, 255)
        } else {
            Color::from_rgba8(142, 149, 162, 255)
        };
        let key_col = if selected || hovered {
            Color::from_rgba8(245, 248, 252, 255)
        } else {
            Color::from_rgba8(185, 192, 204, 255)
        };

        self.stroke_rounded_rect(Rect::new(x, y, w, h), 2.8, 1.25, outline);
        for row in 0..2 {
            let ky = y + 3.0 + row as f32 * 3.2;
            for col in 0..4 {
                let kx = x + 3.0 + col as f32 * 3.7;
                self.fill_rounded_rect(Rect::new(kx, ky, 2.5, 2.0), 0.5, key_col);
            }
        }
        self.fill_rounded_rect(Rect::new(x + 5.2, y + 9.4, 9.6, 1.8), 0.6, key_col);
    }

    pub fn draw_flag(&mut self, r: Rect, lang: Language) {
        let px_x = self.s(r.x).floor() as i32;
        let px_y = self.s(r.y).floor() as i32;
        let px_w = self.s(r.w).ceil().max(1.0) as u32;
        let px_h = self.s(r.h).ceil().max(1.0) as u32;

        let Some(mut sub) = Pixmap::new(px_w, px_h) else {
            return;
        };
        let fw = px_w as f32;
        let fh = px_h as f32;

        match lang {
            Language::Pl => {
                sub.fill(Color::from_rgba8(245, 245, 248, 255));
                if let Some(bot) = tiny_skia::Rect::from_xywh(0.0, fh * 0.5, fw, fh * 0.5) {
                    let mut p = Paint::default();
                    p.set_color(Color::from_rgba8(220, 20, 60, 255));
                    sub.fill_rect(bot, &p, Transform::identity(), None);
                }
            }
            Language::En => {
                let blue = Color::from_rgba8(1, 33, 105, 255);
                let white = Color::from_rgba8(245, 245, 248, 255);
                let red = Color::from_rgba8(200, 16, 46, 255);
                sub.fill(blue);

                let stroke_diag = |pm: &mut Pixmap, width: f32, col: Color| {
                    let mut pb = PathBuilder::new();
                    pb.move_to(0.0, 0.0);
                    pb.line_to(fw, fh);
                    pb.move_to(fw, 0.0);
                    pb.line_to(0.0, fh);
                    if let Some(path) = pb.finish() {
                        let mut p = Paint {
                            anti_alias: true,
                            ..Default::default()
                        };
                        p.set_color(col);
                        let st = Stroke {
                            width,
                            ..Default::default()
                        };
                        pm.stroke_path(&path, &p, &st, Transform::identity(), None);
                    }
                };

                stroke_diag(&mut sub, self.s(3.0), white);
                stroke_diag(&mut sub, self.s(1.3), red);

                let w_bar = (fh * 0.34).max(self.s(3.4));
                let r_bar = (fh * 0.20).max(self.s(1.9));
                let fill_bar = |pm: &mut Pixmap, rx: f32, ry: f32, rw: f32, rh: f32, col: Color| {
                    if let Some(rr) = tiny_skia::Rect::from_xywh(rx, ry, rw, rh) {
                        let mut p = Paint::default();
                        p.set_color(col);
                        pm.fill_rect(rr, &p, Transform::identity(), None);
                    }
                };
                fill_bar(&mut sub, 0.0, (fh - w_bar) * 0.5, fw, w_bar, white);
                fill_bar(&mut sub, (fw - w_bar) * 0.5, 0.0, w_bar, fh, white);
                fill_bar(&mut sub, 0.0, (fh - r_bar) * 0.5, fw, r_bar, red);
                fill_bar(&mut sub, (fw - r_bar) * 0.5, 0.0, r_bar, fh, red);
            }
        }

        self.pixmap.draw_pixmap(
            px_x,
            px_y,
            sub.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        self.stroke_rounded_rect(r, 1.5, 0.8, Color::from_rgba8(0, 0, 0, 120));
    }

    pub fn measure_text(&self, fonts: &Fonts, bold: bool, size: f32, text: &str) -> f32 {
        let Some(font) = fonts.pick(bold) else {
            return text.len() as f32 * size * 0.5;
        };
        let px_scale = PxScale::from(size * self.scale);
        let scaled = font.as_scaled(px_scale);
        let mut cursor = 0.0_f32;
        let mut prev = None;
        for ch in text.chars() {
            let id = font.glyph_id(ch);
            if let Some(p) = prev {
                cursor += scaled.kern(p, id);
            }
            cursor += scaled.h_advance(id);
            prev = Some(id);
        }
        cursor / self.scale
    }

    pub fn draw_text_left(
        &mut self,
        fonts: &Fonts,
        bold: bool,
        size: f32,
        x: f32,
        cy: f32,
        text: &str,
        rgb: (u8, u8, u8),
    ) {
        self.draw_text_aligned(fonts, bold, size, x, cy, text, rgb, 0.0);
    }

    pub fn draw_text_centered(
        &mut self,
        fonts: &Fonts,
        bold: bool,
        size: f32,
        cx: f32,
        cy: f32,
        text: &str,
        rgb: (u8, u8, u8),
    ) {
        self.draw_text_aligned(fonts, bold, size, cx, cy, text, rgb, 0.5);
    }

    fn draw_text_aligned(
        &mut self,
        fonts: &Fonts,
        bold: bool,
        size: f32,
        anchor_x: f32,
        cy: f32,
        text: &str,
        rgb: (u8, u8, u8),
        align: f32,
    ) {
        let Some(font) = fonts.pick(bold) else {
            return;
        };
        let px_scale = PxScale::from(size * self.scale);
        let scaled = font.as_scaled(px_scale);

        let mut cursor = 0.0_f32;
        let mut prev = None;
        let mut glyphs = Vec::with_capacity(text.len());
        for ch in text.chars() {
            let id = font.glyph_id(ch);
            if let Some(p) = prev {
                cursor += scaled.kern(p, id);
            }
            glyphs.push(id.with_scale_and_position(px_scale, ab_glyph::point(cursor, 0.0)));
            cursor += scaled.h_advance(id);
            prev = Some(id);
        }

        let start_x = (anchor_x * self.scale - cursor * align).round();
        let baseline_y = (cy * self.scale + (scaled.ascent() + scaled.descent()) * 0.5).round();
        let (r, g, b) = rgb;

        for mut g_item in glyphs {
            g_item.position.x = (start_x + g_item.position.x).round();
            g_item.position.y = baseline_y;
            if let Some(outlined) = font.outline_glyph(g_item) {
                let bb = outlined.px_bounds();
                let ox = bb.min.x.floor() as i32;
                let oy = bb.min.y.floor() as i32;
                outlined.draw(|gx, gy, cov| {
                    blend_pixel(
                        &mut self.pixmap,
                        ox + gx as i32,
                        oy + gy as i32,
                        r,
                        g,
                        b,
                        cov,
                    );
                });
            }
        }
    }
}

fn blend_pixel(pixmap: &mut Pixmap, px: i32, py: i32, r: u8, g: u8, b: u8, coverage: f32) {
    if px < 0 || py < 0 || px >= pixmap.width() as i32 || py >= pixmap.height() as i32 {
        return;
    }
    let cov = coverage.clamp(0.0, 1.0);
    if cov <= 0.002 {
        return;
    }
    let sa = cov.powf(0.72);

    let idx = ((py as u32 * pixmap.width() + px as u32) * 4) as usize;
    let data = pixmap.data_mut();
    let inv = 1.0 - sa;

    let dr = data[idx] as f32;
    let dg = data[idx + 1] as f32;
    let db = data[idx + 2] as f32;

    data[idx] = (r as f32 * sa + dr * inv).round().min(255.0) as u8;
    data[idx + 1] = (g as f32 * sa + dg * inv).round().min(255.0) as u8;
    data[idx + 2] = (b as f32 * sa + db * inv).round().min(255.0) as u8;
    data[idx + 3] = 255;
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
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
