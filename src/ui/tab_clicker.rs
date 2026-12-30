use crate::config::{format_vk, AppConfig, ClickButton, ClickType, TriggerMode};
use crate::engine::{current_modifiers, RecordingHint, RecordingMode};
use crate::gfx::Rect;
use crate::ui::theme::{Palette, Strings, RGB_MUTED, RGB_TEXT, RGB_WARN};
use crate::ui::{ControlId, WindowState};

fn format_recording_preview(default_prompt: &str) -> String {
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
        default_prompt.to_string()
    } else {
        format!("{} + ...", parts.join(" + "))
    }
}

impl WindowState {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_clicker_tab(
        &mut self,
        cfg: &AppConfig,
        rec_mode: RecordingMode,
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
        self.canvas.rounded_box(
            Rect::new(pad, y, full_w, speed_h),
            9.0,
            p.card,
            1.0,
            p.border,
        );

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

        let act_h = if recording_hint.is_some() {
            160.0
        } else {
            142.0
        };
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

        let rec_start = rec_mode == RecordingMode::StartHotkey;
        let hk_hov = self.hovered == Some(ControlId::BtnHotkey);
        let hk_text = if rec_start {
            format_recording_preview(s.press_key)
        } else {
            cfg.hotkey.display(cfg.language)
        };
        self.canvas.rounded_box(
            hk_r,
            6.0,
            if hk_hov { p.hover } else { p.surface },
            1.0,
            if rec_start {
                p.warn
            } else if hk_hov {
                p.sel_border
            } else {
                p.border
            },
        );
        self.canvas.draw_text_centered(
            &self.fonts,
            !rec_start,
            16.0,
            hk_r.cx(),
            hk_r.cy(),
            &hk_text,
            if rec_start { RGB_WARN } else { RGB_TEXT },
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

        let exit_y = y + 100.0;
        self.canvas.draw_text_left(
            &self.fonts,
            false,
            16.5,
            cx,
            exit_y + 14.0,
            s.exit_label,
            RGB_MUTED,
        );
        let has_exit = cfg.exit_hotkey.is_some();
        let clear_w = 28.0;
        let exit_btn_w = if has_exit {
            field_w - clear_w - 6.0
        } else {
            field_w
        };
        let exit_r = Rect::new(field_x, exit_y, exit_btn_w, 28.0);
        let rec_exit = rec_mode == RecordingMode::ExitHotkey;
        let exit_hov = self.hovered == Some(ControlId::BtnExitHotkey);
        let exit_text = if rec_exit {
            format_recording_preview(s.press_key)
        } else if let Some(ex) = cfg.exit_hotkey {
            ex.display(cfg.language)
        } else {
            s.disabled.to_string()
        };
        self.canvas.rounded_box(
            exit_r,
            6.0,
            if exit_hov { p.hover } else { p.surface },
            1.0,
            if rec_exit {
                p.warn
            } else if exit_hov {
                p.sel_border
            } else {
                p.border
            },
        );
        self.canvas.draw_text_centered(
            &self.fonts,
            has_exit && !rec_exit,
            15.5,
            exit_r.cx(),
            exit_r.cy(),
            &exit_text,
            if rec_exit {
                RGB_WARN
            } else if has_exit {
                RGB_TEXT
            } else {
                RGB_MUTED
            },
        );
        self.hitboxes.push((ControlId::BtnExitHotkey, exit_r));

        if has_exit {
            let clr_r = Rect::new(exit_r.right() + 6.0, exit_y, clear_w, 28.0);
            let clr_hov = self.hovered == Some(ControlId::BtnClearExitHotkey);
            self.canvas.rounded_box(
                clr_r,
                6.0,
                if clr_hov { p.hover } else { p.surface },
                1.0,
                if clr_hov { p.sel_border } else { p.border },
            );
            self.canvas.draw_text_centered(
                &self.fonts,
                false,
                16.0,
                clr_r.cx(),
                clr_r.cy(),
                "×",
                if clr_hov { RGB_TEXT } else { RGB_MUTED },
            );
            self.hitboxes.push((ControlId::BtnClearExitHotkey, clr_r));
        }

        if let Some(RecordingHint::HotkeyConflict) = recording_hint {
            self.canvas.draw_text_left(
                &self.fonts,
                false,
                14.0,
                cx,
                y + 143.0,
                s.hotkey_conflict,
                RGB_WARN,
            );
        }

        y += act_h + 9.0;

        let is_keyboard = cfg.click_button == ClickButton::Keyboard;
        let click_h = if is_keyboard { 142.0 } else { 108.0 };
        self.canvas.rounded_box(
            Rect::new(pad, y, full_w, click_h),
            9.0,
            p.card,
            1.0,
            p.border,
        );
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
        let quarter_fw = (field_w - 18.0) / 4.0;
        let btns = [
            (ClickButton::Left, ControlId::BtnLeft),
            (ClickButton::Right, ControlId::BtnRight),
            (ClickButton::Middle, ControlId::BtnMiddle),
            (ClickButton::Keyboard, ControlId::BtnKeyboard),
        ];
        for (i, (b, cid)) in btns.iter().enumerate() {
            let bx = field_x + i as f32 * (quarter_fw + 6.0);
            let r = Rect::new(bx, btn_y, quarter_fw, 28.0);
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
            if *b == ClickButton::Keyboard {
                self.canvas
                    .draw_keyboard_icon(r.cx(), r.cy(), selected, hov);
            } else {
                self.canvas
                    .draw_mouse_icon(r.cx(), r.cy(), *b, selected, hov);
            }
            self.hitboxes.push((*cid, r));
        }

        let mut next_y = y + 66.0;
        if is_keyboard {
            self.canvas.draw_text_left(
                &self.fonts,
                false,
                16.5,
                cx,
                next_y + 14.0,
                s.key_label,
                RGB_MUTED,
            );
            let key_r = Rect::new(field_x, next_y, field_w, 28.0);
            let rec_key = rec_mode == RecordingMode::PressKey;
            let key_hov = self.hovered == Some(ControlId::BtnPressKey);
            let key_text = if rec_key {
                s.press_key.to_string()
            } else {
                format_vk(cfg.click_key_vk)
            };
            self.canvas.rounded_box(
                key_r,
                6.0,
                if key_hov { p.hover } else { p.surface },
                1.0,
                if rec_key {
                    p.warn
                } else if key_hov {
                    p.sel_border
                } else {
                    p.border
                },
            );
            self.canvas.draw_text_centered(
                &self.fonts,
                !rec_key,
                16.0,
                key_r.cx(),
                key_r.cy(),
                &key_text,
                if rec_key { RGB_WARN } else { RGB_TEXT },
            );
            self.hitboxes.push((ControlId::BtnPressKey, key_r));
            next_y += 34.0;
        }

        self.canvas.draw_text_left(
            &self.fonts,
            false,
            16.5,
            cx,
            next_y + 14.0,
            s.type_label,
            RGB_MUTED,
        );
        self.draw_seg(
            Rect::new(field_x, next_y, half_fw, 28.0),
            ClickType::Single.label(cfg.language),
            cfg.click_type == ClickType::Single,
            ControlId::TypeSingle,
        );
        self.draw_seg(
            Rect::new(field_x + half_fw + 6.0, next_y, half_fw, 28.0),
            ClickType::Double.label(cfg.language),
            cfg.click_type == ClickType::Double,
            ControlId::TypeDouble,
        );
    }
}
