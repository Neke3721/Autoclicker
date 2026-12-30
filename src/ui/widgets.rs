use crate::config::Language;
use crate::gfx::Rect;
use crate::ui::theme::{palette, rgba, RGB_MUTED, RGB_TEXT};
use crate::ui::{ControlId, WindowState};

impl WindowState {
    pub(super) fn draw_seg(&mut self, r: Rect, label: &str, selected: bool, id: ControlId) {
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

    pub(super) fn draw_lang_seg(
        &mut self,
        r: Rect,
        lang: Language,
        label: &str,
        selected: bool,
        id: ControlId,
    ) {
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
        let flag_w = 18.0;
        let flag_h = 12.0;
        let gap = 7.0;
        let tw = self.canvas.measure_text(&self.fonts, selected, 15.0, label);
        let total_w = flag_w + gap + tw;
        let start_x = r.cx() - total_w * 0.5;
        self.canvas.draw_flag(
            Rect::new(start_x, r.cy() - flag_h * 0.5, flag_w, flag_h),
            lang,
        );
        self.canvas.draw_text_left(
            &self.fonts,
            selected,
            15.0,
            start_x + flag_w + gap,
            r.cy(),
            label,
            if selected || hov { RGB_TEXT } else { RGB_MUTED },
        );
        self.hitboxes.push((id, r));
    }

    pub(super) fn draw_checkbox(&mut self, r: Rect, label: &str, checked: bool, id: ControlId) {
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
            self.canvas.draw_checkmark(box_r, rgba(46, 204, 113, 255));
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_slider_row(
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
        let thumb_r = if active {
            6.8
        } else if hov {
            6.3
        } else {
            5.8
        };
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

    pub(super) fn draw_numeric_box(
        &mut self,
        r: Rect,
        id: ControlId,
        val: i32,
        suffix: &str,
        enabled: bool,
    ) {
        let p = palette(self.shared.config.lock().unwrap().theme);
        let focus_data = self
            .focused_num
            .as_ref()
            .and_then(|(fid, buf, fresh)| (*fid == id).then(|| (buf.clone(), *fresh)));
        let focused = focus_data.is_some();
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
            p.accent
        } else if hov {
            p.sel_border
        } else {
            p.num_border
        };

        self.canvas
            .rounded_box(r, 7.5, fill, if focused { 1.5 } else { 1.0 }, border);

        if let Some((buf, fresh)) = focus_data {
            let tw = self.canvas.measure_text(&self.fonts, false, 17.0, &buf);
            if fresh && !buf.is_empty() {
                let sel_w = (tw + 8.0).min(r.w - 8.0);
                self.canvas.fill_rounded_rect(
                    Rect::new(r.cx() - sel_w * 0.5, r.y + 3.5, sel_w, r.h - 7.0),
                    3.5,
                    rgba(46, 204, 113, 110),
                );
            }
            if !buf.is_empty() {
                self.canvas.draw_text_centered(
                    &self.fonts,
                    false,
                    17.0,
                    r.cx(),
                    r.cy(),
                    &buf,
                    if fresh { (255, 255, 255) } else { RGB_TEXT },
                );
            }
            if !fresh {
                let caret_x = (r.cx() + tw * 0.5 + 2.0).min(r.right() - 5.0);
                self.canvas
                    .draw_line(caret_x, r.y + 5.0, caret_x, r.y + r.h - 5.0, 1.5, p.accent);
            }
        } else {
            let txt = if suffix.is_empty() {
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
        }

        if enabled {
            self.hitboxes.push((id, r));
        }
    }
}
