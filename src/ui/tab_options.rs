use crate::config::{AppConfig, AutoStopMode, ClickPositionMode, Language, OverlayPosition, Theme};
use crate::gfx::Rect;
use crate::ui::theme::{rgba, Palette, Strings, RGB_MUTED, RGB_TEXT, RGB_WARN};
use crate::ui::{ControlId, WindowState};

fn truncate_text(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_string()
    } else {
        let mut s: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

impl WindowState {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_options_tab(
        &mut self,
        cfg: &AppConfig,
        is_picking_point: bool,
        pad: f32,
        full_w: f32,
        mut y: f32,
        p: Palette,
        s: &Strings,
    ) -> (Option<Rect>, Option<Rect>) {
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
                if is_picking_point {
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
                if is_picking_point {
                    s.pick_prompt
                } else {
                    s.pick_point
                },
                if is_picking_point { RGB_WARN } else { RGB_TEXT },
            );
            self.hitboxes.push((ControlId::BtnPickPoint, pick_r));
        }

        y += pos_h + 8.0;

        let win_h = 46.0;
        self.canvas
            .rounded_box(Rect::new(pad, y, full_w, win_h), 9.0, p.card, 1.0, p.border);

        let wl_row_y = y + 11.0;
        let wl_tw = self
            .canvas
            .measure_text(&self.fonts, false, 16.5, s.window_lock);
        self.draw_checkbox(
            Rect::new(cx, wl_row_y, 17.0 + 7.0 + wl_tw, 24.0),
            s.window_lock,
            cfg.window_lock_enabled,
            ControlId::CheckWindowLock,
        );

        let has_win_target = cfg.has_window_lock_target();
        let clr_w = if has_win_target { 26.0 } else { 0.0 };
        let clr_gap = if has_win_target { 5.0 } else { 0.0 };
        let win_dd_w = (cw - (17.0 + 7.0 + wl_tw + 12.0) - clr_w - clr_gap).clamp(115.0, 176.0);
        let win_dd_x = cx + cw - clr_w - clr_gap - win_dd_w;
        let win_dd_r = Rect::new(win_dd_x, wl_row_y - 2.0, win_dd_w, 28.0);
        let win_dd_hov = self.hovered == Some(ControlId::DropdownWindowLock);
        let win_dd_fill = if self.window_dropdown_open {
            p.selected
        } else if win_dd_hov {
            p.hover
        } else {
            p.surface
        };
        self.canvas.rounded_box(
            win_dd_r,
            6.0,
            win_dd_fill,
            1.0,
            if self.window_dropdown_open || win_dd_hov {
                p.sel_border
            } else {
                p.border
            },
        );
        let max_win_chars = ((win_dd_w - 28.0) / 7.5).floor().max(10.0) as usize;
        let win_dd_label = if !cfg.window_lock_process.is_empty() {
            truncate_text(&cfg.window_lock_process, max_win_chars)
        } else if !cfg.window_lock_title.is_empty() {
            truncate_text(&cfg.window_lock_title, max_win_chars)
        } else {
            s.select_window.to_string()
        };
        self.canvas.draw_text_left(
            &self.fonts,
            false,
            14.5,
            win_dd_r.x + 9.0,
            win_dd_r.cy(),
            &win_dd_label,
            if has_win_target && cfg.window_lock_enabled {
                RGB_TEXT
            } else {
                RGB_MUTED
            },
        );
        self.canvas.draw_chevron_down(
            win_dd_r.right() - 12.0,
            win_dd_r.cy(),
            3.6,
            rgba(142, 149, 162, 255),
        );
        self.hitboxes
            .push((ControlId::DropdownWindowLock, win_dd_r));
        let window_dropdown_anchor = Some(win_dd_r);

        if has_win_target {
            let clr_r = Rect::new(win_dd_r.right() + 5.0, wl_row_y - 2.0, 26.0, 28.0);
            let clr_hov = self.hovered == Some(ControlId::BtnClearWindowLock);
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
            self.hitboxes.push((ControlId::BtnClearWindowLock, clr_r));
        }

        y += win_h + 8.0;

        let stop_h = if cfg.auto_stop_mode != AutoStopMode::None {
            104.0
        } else {
            72.0
        };
        self.canvas.rounded_box(
            Rect::new(pad, y, full_w, stop_h),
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

        let ov_h = if cfg.overlay_enabled { 162.0 } else { 130.0 };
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

        let snd_tw = self
            .canvas
            .measure_text(&self.fonts, false, 16.5, s.sound_feedback);
        self.draw_checkbox(
            Rect::new(cx, next_y, 17.0 + 7.0 + snd_tw, 24.0),
            s.sound_feedback,
            cfg.sound_feedback,
            ControlId::CheckSoundFeedback,
        );
        next_y += 28.0;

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

        let app_h = 104.0;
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

        (overlay_dropdown_anchor, window_dropdown_anchor)
    }

    pub(super) fn render_window_dropdown(
        &mut self,
        cfg: &AppConfig,
        anchor: Rect,
        p: Palette,
        s: &Strings,
    ) {
        let item_h = 28.0;
        let max_items = 9usize;
        let count = self.open_windows.len().min(max_items);
        let rows = count.max(1);
        let popup_w = anchor.w.max(256.0);
        let popup_x = (anchor.right() - popup_w).max(16.0);
        let popup_h = item_h * rows as f32 + 6.0;
        let space_below = self.logical_h - anchor.y - anchor.h - 14.0;
        let popup_y = if space_below >= popup_h {
            anchor.y + anchor.h + 4.0
        } else {
            (anchor.y - popup_h - 4.0).max(12.0)
        };
        let popup_r = Rect::new(popup_x, popup_y, popup_w, popup_h);
        self.canvas
            .rounded_box(popup_r, 7.0, p.popup_bg, 1.0, p.sel_border);

        if count == 0 {
            self.canvas.draw_text_centered(
                &self.fonts,
                false,
                14.5,
                popup_r.cx(),
                popup_r.cy(),
                s.no_open_windows,
                RGB_MUTED,
            );
            return;
        }

        let max_chars = ((popup_w - 22.0) / 7.5).floor().max(16.0) as usize;
        for idx in 0..count {
            let win = self.open_windows[idx].clone();
            let item_r = Rect::new(
                popup_r.x + 3.0,
                popup_r.y + 3.0 + idx as f32 * item_h,
                popup_r.w - 6.0,
                item_h,
            );
            let cid = ControlId::WindowDropdownItem(idx as u8);
            let is_cur = if !win.process.is_empty() && !cfg.window_lock_process.is_empty() {
                cfg.window_lock_process.eq_ignore_ascii_case(&win.process)
            } else {
                cfg.window_lock_title == win.title
            };
            let is_hov = self.hovered == Some(cid);
            if is_hov || is_cur {
                self.canvas.fill_rounded_rect(
                    item_r,
                    5.0,
                    if is_hov { p.hover } else { p.selected },
                );
            }
            if !win.process.is_empty() {
                let proc_display = truncate_text(&win.process, max_chars);
                self.canvas.draw_text_left(
                    &self.fonts,
                    is_cur,
                    14.0,
                    item_r.x + 9.0,
                    item_r.cy(),
                    &proc_display,
                    if is_cur || is_hov {
                        RGB_TEXT
                    } else {
                        (200, 206, 218)
                    },
                );
                let proc_w = self
                    .canvas
                    .measure_text(&self.fonts, is_cur, 14.0, &proc_display);
                let rem_w = item_r.w - 18.0 - proc_w - 8.0;
                if rem_w > 46.0 && !win.title.is_empty() {
                    let title_chars = (rem_w / 7.2).floor().max(4.0) as usize;
                    let title_display = truncate_text(&win.title, title_chars);
                    self.canvas.draw_text_left(
                        &self.fonts,
                        false,
                        13.5,
                        item_r.x + 9.0 + proc_w + 8.0,
                        item_r.cy(),
                        &title_display,
                        RGB_MUTED,
                    );
                }
            } else {
                let display = truncate_text(&win.title, max_chars);
                self.canvas.draw_text_left(
                    &self.fonts,
                    is_cur,
                    14.0,
                    item_r.x + 9.0,
                    item_r.cy(),
                    &display,
                    if is_cur || is_hov {
                        RGB_TEXT
                    } else {
                        RGB_MUTED
                    },
                );
            }
            self.popup_hitboxes.push((cid, item_r));
        }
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
                if is_cur || is_hov {
                    RGB_TEXT
                } else {
                    RGB_MUTED
                },
            );
            self.popup_hitboxes.push((cid, item_r));
        }
    }
}
