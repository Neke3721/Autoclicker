use crate::config::{
    AppConfig, AutoStopMode, ClickPositionMode, Language, OverlayPosition, Theme,
};
use crate::gfx::Rect;
use crate::ui::theme::{rgba, Palette, Strings, RGB_MUTED, RGB_TEXT, RGB_WARN};
use crate::ui::{ControlId, WindowState};

impl WindowState {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_options_tab(
        &mut self,
        cfg: &AppConfig,
        is_picking: bool,
        pad: f32,
        full_w: f32,
        mut y: f32,
        p: Palette,
        s: &Strings,
    ) -> Option<Rect> {
        let cx = pad + 12.0;
        let cw = full_w - 24.0;
        let mut overlay_dropdown_anchor = None;

        let pos_h = if cfg.position_mode == ClickPositionMode::Fixed {
            106.0
        } else {
            72.0
        };
        self.canvas
            .rounded_box(Rect::new(pad, y, full_w, pos_h), 9.0, p.card, 1.0, p.border);
        self.canvas.draw_text_left(
            &self.fonts,
            true,
            13.5,
            cx,
            y + 17.0,
            s.sec_position,
            RGB_MUTED,
        );

        let half_cw = (cw - 6.0) * 0.5;
        self.draw_seg(
            Rect::new(cx, y + 31.0, half_cw, 28.0),
            s.pos_cursor,
            cfg.position_mode == ClickPositionMode::Cursor,
            ControlId::PosCursor,
        );
        self.draw_seg(
            Rect::new(cx + half_cw + 6.0, y + 31.0, half_cw, 28.0),
            s.pos_fixed,
            cfg.position_mode == ClickPositionMode::Fixed,
            ControlId::PosFixed,
        );

        if cfg.position_mode == ClickPositionMode::Fixed {
            let row_y = y + 67.0;
            self.canvas
                .draw_text_left(&self.fonts, false, 16.5, cx, row_y + 13.0, "X", RGB_MUTED);
            self.draw_numeric_box(
                Rect::new(cx + 18.0, row_y, 52.0, 26.0),
                ControlId::NumFixedX,
                cfg.fixed_x,
                "",
                true,
            );
            self.canvas.draw_text_left(
                &self.fonts,
                false,
                16.5,
                cx + 80.0,
                row_y + 13.0,
                "Y",
                RGB_MUTED,
            );
            self.draw_numeric_box(
                Rect::new(cx + 98.0, row_y, 52.0, 26.0),
                ControlId::NumFixedY,
                cfg.fixed_y,
                "",
                true,
            );

            let pick_w = 124.0;
            let pick_r = Rect::new(cx + cw - pick_w, row_y, pick_w, 26.0);
            let pick_hov = self.hovered == Some(ControlId::BtnPickPoint);
            self.canvas.rounded_box(
                pick_r,
                6.0,
                if pick_hov { p.hover } else { p.surface },
                1.0,
                if is_picking {
                    p.warn
                } else if pick_hov {
                    p.sel_border
                } else {
                    p.border
                },
            );
            self.canvas.draw_text_centered(
                &self.fonts,
                false,
                15.0,
                pick_r.cx(),
                pick_r.cy(),
                if is_picking {
                    s.pick_prompt
                } else {
                    s.pick_point
                },
                if is_picking { RGB_WARN } else { RGB_TEXT },
            );
            self.hitboxes.push((ControlId::BtnPickPoint, pick_r));
        }

        y += pos_h + 8.0;

        let stop_h = if cfg.auto_stop_mode != AutoStopMode::None {
            104.0
        } else {
            72.0
        };
        self.canvas
            .rounded_box(Rect::new(pad, y, full_w, stop_h), 9.0, p.card, 1.0, p.border);
        self.canvas.draw_text_left(
            &self.fonts,
            true,
            13.5,
            cx,
            y + 17.0,
            s.sec_autostop,
            RGB_MUTED,
        );

        let third_cw = (cw - 12.0) / 3.0;
        self.draw_seg(
            Rect::new(cx, y + 31.0, third_cw, 28.0),
            s.stop_none,
            cfg.auto_stop_mode == AutoStopMode::None,
            ControlId::StopNone,
        );
        self.draw_seg(
            Rect::new(cx + third_cw + 6.0, y + 31.0, third_cw, 28.0),
            s.stop_clicks,
            cfg.auto_stop_mode == AutoStopMode::Clicks,
            ControlId::StopClicks,
        );
        self.draw_seg(
            Rect::new(cx + (third_cw + 6.0) * 2.0, y + 31.0, third_cw, 28.0),
            s.stop_time,
            cfg.auto_stop_mode == AutoStopMode::Seconds,
            ControlId::StopSeconds,
        );

        match cfg.auto_stop_mode {
            AutoStopMode::Clicks => {
                let ry = y + 66.0;
                self.canvas.draw_text_left(
                    &self.fonts,
                    false,
                    16.5,
                    cx,
                    ry + 12.5,
                    s.click_limit,
                    RGB_MUTED,
                );
                self.draw_numeric_box(
                    Rect::new(cx + cw - 68.0, ry, 68.0, 25.0),
                    ControlId::NumStopClicks,
                    cfg.auto_stop_clicks as i32,
                    "",
                    true,
                );
            }
            AutoStopMode::Seconds => {
                let ry = y + 66.0;
                self.canvas.draw_text_left(
                    &self.fonts,
                    false,
                    16.5,
                    cx,
                    ry + 12.5,
                    s.stop_after,
                    RGB_MUTED,
                );
                self.draw_numeric_box(
                    Rect::new(cx + cw - 68.0, ry, 68.0, 25.0),
                    ControlId::NumStopSeconds,
                    cfg.auto_stop_seconds as i32,
                    "s",
                    true,
                );
            }
            AutoStopMode::None => {}
        }

        y += stop_h + 8.0;

        let ov_h = if cfg.overlay_enabled { 134.0 } else { 102.0 };
        self.canvas
            .rounded_box(Rect::new(pad, y, full_w, ov_h), 9.0, p.card, 1.0, p.border);
        self.canvas.draw_text_left(
            &self.fonts,
            true,
            13.5,
            cx,
            y + 17.0,
            s.sec_overlay_tray,
            RGB_MUTED,
        );

        let row1_y = y + 32.0;
        let ov_tw = self
            .canvas
            .measure_text(&self.fonts, false, 16.5, s.show_overlay);
        self.draw_checkbox(
            Rect::new(cx, row1_y + 2.0, 17.0 + 7.0 + ov_tw, 24.0),
            s.show_overlay,
            cfg.overlay_enabled,
            ControlId::CheckOverlay,
        );

        let dd_w = 148.0;
        let dd_r = Rect::new(cx + cw - dd_w, row1_y, dd_w, 28.0);
        let dd_hov = self.hovered == Some(ControlId::DropdownOverlayPos);
        let dd_fill = if !cfg.overlay_enabled {
            p.dd_disabled_bg
        } else if self.dropdown_open {
            p.selected
        } else if dd_hov {
            p.hover
        } else {
            p.surface
        };
        self.canvas.rounded_box(
            dd_r,
            6.0,
            dd_fill,
            1.0,
            if self.dropdown_open || (dd_hov && cfg.overlay_enabled) {
                p.sel_border
            } else {
                p.border
            },
        );
        self.canvas.draw_text_left(
            &self.fonts,
            false,
            15.5,
            dd_r.x + 10.0,
            dd_r.cy(),
            cfg.overlay_position.label(cfg.language),
            if cfg.overlay_enabled {
                RGB_TEXT
            } else {
                RGB_MUTED
            },
        );
        self.canvas.draw_chevron_down(
            dd_r.right() - 13.0,
            dd_r.cy(),
            3.8,
            rgba(142, 149, 162, 255),
        );
        if cfg.overlay_enabled {
            self.hitboxes.push((ControlId::DropdownOverlayPos, dd_r));
            overlay_dropdown_anchor = Some(dd_r);
        }

        let mut next_y = y + 68.0;
        if cfg.overlay_enabled {
            let pct = (cfg.overlay_opacity * 100.0).round() as u32;
            self.draw_slider_row(
                cx,
                next_y,
                cw,
                s.opacity,
                pct,
                25,
                100,
                "%",
                ControlId::SliderOpacity,
                ControlId::NumOpacity,
            );
            next_y += 32.0;
        }

        let ctt_tw = self
            .canvas
            .measure_text(&self.fonts, false, 16.5, s.close_to_tray);
        self.draw_checkbox(
            Rect::new(cx, next_y, 17.0 + 7.0 + ctt_tw, 24.0),
            s.close_to_tray,
            cfg.close_to_tray,
            ControlId::CheckCloseToTray,
        );

        y += ov_h + 8.0;

        let app_h = 106.0;
        self.canvas
            .rounded_box(Rect::new(pad, y, full_w, app_h), 9.0, p.card, 1.0, p.border);
        self.canvas.draw_text_left(
            &self.fonts,
            true,
            13.5,
            cx,
            y + 17.0,
            s.sec_appearance,
            RGB_MUTED,
        );

        let app_label_w = 80.0;
        let app_fx = cx + app_label_w;
        let app_fw = cw - app_label_w;
        let app_half = (app_fw - 6.0) * 0.5;

        let theme_y = y + 31.0;
        self.canvas.draw_text_left(
            &self.fonts,
            false,
            16.5,
            cx,
            theme_y + 14.0,
            s.theme_label,
            RGB_MUTED,
        );
        self.draw_seg(
            Rect::new(app_fx, theme_y, app_half, 28.0),
            "OLED",
            cfg.theme == Theme::Oled,
            ControlId::ThemeOled,
        );
        self.draw_seg(
            Rect::new(app_fx + app_half + 6.0, theme_y, app_half, 28.0),
            "Dark",
            cfg.theme == Theme::Dark,
            ControlId::ThemeDark,
        );

        let lang_y = y + 65.0;
        self.canvas.draw_text_left(
            &self.fonts,
            false,
            16.5,
            cx,
            lang_y + 14.0,
            s.lang_label,
            RGB_MUTED,
        );
        self.draw_lang_seg(
            Rect::new(app_fx, lang_y, app_half, 28.0),
            Language::En,
            "English",
            cfg.language == Language::En,
            ControlId::LangEn,
        );
        self.draw_lang_seg(
            Rect::new(app_fx + app_half + 6.0, lang_y, app_half, 28.0),
            Language::Pl,
            "Polski",
            cfg.language == Language::Pl,
            ControlId::LangPl,
        );

        overlay_dropdown_anchor
    }

    pub(super) fn render_overlay_dropdown(&mut self, cfg: &AppConfig, anchor: Rect, p: Palette) {
        let item_h = 28.0;
        let popup_h = item_h * OverlayPosition::ALL.len() as f32 + 6.0;
        let popup_r = Rect::new(anchor.x, anchor.y - popup_h - 4.0, anchor.w, popup_h);
        self.canvas
            .rounded_box(popup_r, 7.0, p.popup_bg, 1.0, p.sel_border);
        for (i, pos) in OverlayPosition::ALL.iter().enumerate() {
            let item_r = Rect::new(
                popup_r.x + 3.0,
                popup_r.y + 3.0 + i as f32 * item_h,
                popup_r.w - 6.0,
                item_h,
            );
            let cid = ControlId::DropdownItem(pos.to_u8());
            let is_cur = cfg.overlay_position == *pos;
            let is_hov = self.hovered == Some(cid);
            if is_hov || is_cur {
                self.canvas.fill_rounded_rect(
                    item_r,
                    5.0,
                    if is_hov { p.hover } else { p.selected },
                );
            }
            self.canvas.draw_text_left(
                &self.fonts,
                is_cur,
                15.5,
                item_r.x + 10.0,
                item_r.cy(),
                pos.label(cfg.language),
                if is_cur || is_hov { RGB_TEXT } else { RGB_MUTED },
            );
            self.popup_hitboxes.push((cid, item_r));
        }
    }
}
