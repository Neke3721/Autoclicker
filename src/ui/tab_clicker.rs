use crate::config::{AppConfig, ClickButton, ClickType, TriggerMode};
use crate::engine::{current_modifiers, RecordingHint};
use crate::gfx::Rect;
use crate::ui::theme::{Palette, Strings, RGB_MUTED, RGB_TEXT, RGB_WARN};
use crate::ui::{ControlId, WindowState};

impl WindowState {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_clicker_tab(
        &mut self,
        cfg: &AppConfig,
        is_recording: bool,
        recording_hint: Option<RecordingHint>,
        pad: f32,
        full_w: f32,
        mut y: f32,
        p: Palette,
        s: &Strings,
    ) {
        let cx = pad + 12.0;
        let cw = full_w - 24.0;

        let speed_h = if cfg.random_cps { 136.0 } else { 105.0 };
        self.canvas
            .rounded_box(Rect::new(pad, y, full_w, speed_h), 9.0, p.card, 1.0, p.border);

        let row1_cy = y + 19.0;
        self.canvas
            .draw_text_left(&self.fonts, true, 13.5, cx, row1_cy, s.sec_speed, RGB_MUTED);
        let rand_tw = self
            .canvas
            .measure_text(&self.fonts, false, 16.5, s.random_range);
        let rand_r = Rect::new(
            cx + cw - (17.0 + 7.0 + rand_tw),
            row1_cy - 10.0,
            17.0 + 7.0 + rand_tw,
            20.0,
        );
        self.draw_checkbox(
            rand_r,
            s.random_range,
            cfg.random_cps,
            ControlId::CheckRandomCps,
        );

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
            .rounded_box(Rect::new(pad, y, full_w, act_h), 9.0, p.card, 1.0, p.border);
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
            if hk_hov { p.hover } else { p.surface },
            1.0,
            if is_recording {
                p.warn
            } else if hk_hov {
                p.sel_border
            } else {
                p.border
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
        self.canvas
            .rounded_box(Rect::new(pad, y, full_w, click_h), 9.0, p.card, 1.0, p.border);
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
            let r = Rect::new(bx, btn_y, third_fw, 28.0);
            let selected = cfg.click_button == *b;
            let hov = self.hovered == Some(*cid);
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
            self.canvas
                .draw_mouse_icon(r.cx(), r.cy(), *b, selected, hov);
            self.hitboxes.push((*cid, r));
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
}
