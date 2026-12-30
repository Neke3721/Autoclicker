use crate::gfx::Rect;
use crate::ui::theme::{rgba, Palette, Strings, RGB_MUTED, RGB_TEXT};
use crate::ui::{ControlId, WindowState, TARGET_PANEL_W, WINDOW_W};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use tiny_skia::Color;

pub(super) struct TargetState {
    pub open: bool,
    pub center: (f32, f32),
    pub radius: f32,
    pub clicks: VecDeque<Instant>,
    pub last_click: Option<Instant>,
    pub total_clicks: u64,
    pub hits: VecDeque<(f32, f32, Instant)>,
    pub timer_active: bool,
}

impl TargetState {
    pub fn new() -> Self {
        Self {
            open: false,
            center: (0.0, 0.0),
            radius: 0.0,
            clicks: VecDeque::with_capacity(128),
            last_click: None,
            total_clicks: 0,
            hits: VecDeque::with_capacity(8),
            timer_active: false,
        }
    }

    pub fn reset(&mut self) {
        self.total_clicks = 0;
        self.clicks.clear();
        self.last_click = None;
        self.hits.clear();
    }

    pub fn try_hit(&mut self, mx: f32, my: f32) -> bool {
        if !self.open {
            return false;
        }
        let dx = mx - self.center.0;
        let dy = my - self.center.1;
        if dx * dx + dy * dy > self.radius * self.radius {
            return false;
        }

        let now = Instant::now();
        self.total_clicks += 1;
        self.last_click = Some(now);
        self.clicks.push_back(now);
        self.prune(now);

        self.hits.push_back((dx, dy, now));
        while self.hits.len() > 8 {
            self.hits.pop_front();
        }
        true
    }

    pub fn prune(&mut self, now: Instant) {
        let two_secs = Duration::from_secs(2);
        if let Some(last) = self.last_click {
            if now.duration_since(last) >= two_secs {
                self.clicks.clear();
                self.last_click = None;
            }
        }
        while let Some(&front) = self.clicks.front() {
            if now.duration_since(front) > two_secs {
                self.clicks.pop_front();
            } else {
                break;
            }
        }
        let fade_dur = Duration::from_millis(280);
        while let Some(&(_, _, t)) = self.hits.front() {
            if now.duration_since(t) > fade_dur {
                self.hits.pop_front();
            } else {
                break;
            }
        }
    }

    pub fn is_active(&self) -> bool {
        self.last_click.is_some() || !self.hits.is_empty()
    }

    pub fn current_cps(&mut self) -> f64 {
        let now = Instant::now();
        self.prune(now);
        let count = self.clicks.len();
        if count == 0 {
            return 0.0;
        }
        if count == 1 {
            return 1.0;
        }
        let oldest = *self.clicks.front().unwrap();
        let span = now.duration_since(oldest).as_secs_f64();
        if span >= 1.95 {
            count as f64 / 2.0
        } else {
            (count - 1) as f64 / span.max(0.05)
        }
    }
}

impl WindowState {
    pub(super) fn render_target_panel(&mut self, pad: f32, p: Palette, s: &Strings) {
        let panel_x = WINDOW_W;
        let panel_w = TARGET_PANEL_W - pad;
        let panel_y = pad;
        let panel_h = self.logical_h - pad * 2.0;
        let panel_r = Rect::new(panel_x, panel_y, panel_w, panel_h);
        self.canvas
            .rounded_box(panel_r, 9.0, p.card, 1.0, p.border);

        let pcx = panel_r.x + 12.0;
        let pcw = panel_r.w - 24.0;

        self.canvas.draw_text_left(
            &self.fonts,
            true,
            13.5,
            pcx,
            panel_r.y + 19.0,
            s.sec_target,
            RGB_MUTED,
        );

        let reset_w = 54.0;
        let reset_r = Rect::new(pcx + pcw - reset_w, panel_r.y + 8.0, reset_w, 22.0);
        let reset_hov = self.hovered == Some(ControlId::TargetResetBtn);
        self.canvas.rounded_box(
            reset_r,
            5.0,
            if reset_hov { p.hover } else { p.surface },
            1.0,
            if reset_hov { p.sel_border } else { p.border },
        );
        self.canvas.draw_text_centered(
            &self.fonts,
            false,
            13.0,
            reset_r.cx(),
            reset_r.cy(),
            s.target_reset,
            if reset_hov { RGB_TEXT } else { RGB_MUTED },
        );
        self.hitboxes.push((ControlId::TargetResetBtn, reset_r));

        let stats_h = 58.0;
        let hint_h = 18.0;
        let area_top = panel_r.y + 42.0;
        let area_bottom = panel_r.y + panel_r.h - stats_h - hint_h - 24.0;
        let max_d = (pcw - 8.0).min((area_bottom - area_top).max(120.0));
        let radius = (max_d * 0.5).clamp(62.0, 92.0);
        let tcx = panel_r.cx();
        let tcy = (area_top + area_bottom) * 0.5;
        self.target.center = (tcx, tcy);
        self.target.radius = radius;

        let rings: [(f32, Color, Color); 10] = [
            (1.00, rgba(236, 238, 242, 255), rgba(40, 42, 48, 255)),
            (0.90, rgba(236, 238, 242, 255), rgba(40, 42, 48, 255)),
            (0.80, rgba(20, 22, 26, 255), rgba(90, 94, 104, 255)),
            (0.70, rgba(20, 22, 26, 255), rgba(70, 74, 84, 255)),
            (0.60, rgba(168, 172, 180, 255), rgba(34, 36, 42, 255)),
            (0.50, rgba(168, 172, 180, 255), rgba(34, 36, 42, 255)),
            (0.40, rgba(72, 76, 86, 255), rgba(20, 22, 26, 255)),
            (0.30, rgba(72, 76, 86, 255), rgba(20, 22, 26, 255)),
            (0.20, rgba(238, 240, 244, 255), rgba(32, 34, 40, 255)),
            (0.10, rgba(238, 240, 244, 255), rgba(32, 34, 40, 255)),
        ];
        for &(frac, fill, stroke) in &rings {
            let rr = radius * frac;
            self.canvas.fill_circle(tcx, tcy, rr, fill);
            self.canvas.stroke_circle(tcx, tcy, rr, 0.9, stroke);
        }
        let cross = (radius * 0.045).max(3.5);
        let cross_col = rgba(18, 20, 24, 255);
        self.canvas
            .draw_line(tcx - cross, tcy, tcx + cross, tcy, 1.1, cross_col);
        self.canvas
            .draw_line(tcx, tcy - cross, tcx, tcy + cross, 1.1, cross_col);

        let now = Instant::now();
        let hits_snapshot: Vec<(f32, f32, Instant)> = self.target.hits.iter().copied().collect();
        for (hx, hy, t) in hits_snapshot {
            let age = now.duration_since(t).as_secs_f32() / 0.28;
            if age < 1.0 {
                let alpha = ((1.0 - age) * 210.0).round() as u8;
                let r_ring = 3.0 + age * 9.0;
                self.canvas.stroke_circle(
                    tcx + hx,
                    tcy + hy,
                    r_ring,
                    1.4,
                    rgba(255, 255, 255, alpha),
                );
                self.canvas.fill_circle(
                    tcx + hx,
                    tcy + hy,
                    2.0,
                    rgba(255, 255, 255, alpha),
                );
            }
        }

        let target_box = Rect::new(tcx - radius, tcy - radius, radius * 2.0, radius * 2.0);
        self.hitboxes.push((ControlId::TargetArea, target_box));

        let cps_val = self.target.current_cps();
        let cps_str = if cps_val == 0.0 {
            "0.0".to_string()
        } else {
            format!("{:.1}", cps_val)
        };
        let total_str = self.target.total_clicks.to_string();

        let stats_y = panel_r.y + panel_r.h - stats_h - hint_h - 14.0;
        let stat_w = (pcw - 8.0) * 0.5;

        let cps_box = Rect::new(pcx, stats_y, stat_w, stats_h);
        self.canvas
            .rounded_box(cps_box, 7.0, p.surface, 1.0, p.border);
        self.canvas.draw_text_centered(
            &self.fonts,
            true,
            22.0,
            cps_box.cx(),
            cps_box.y + 22.0,
            &cps_str,
            RGB_TEXT,
        );
        self.canvas.draw_text_centered(
            &self.fonts,
            true,
            11.5,
            cps_box.cx(),
            cps_box.y + 44.0,
            "CPS",
            RGB_MUTED,
        );

        let total_box = Rect::new(pcx + stat_w + 8.0, stats_y, stat_w, stats_h);
        self.canvas
            .rounded_box(total_box, 7.0, p.surface, 1.0, p.border);
        self.canvas.draw_text_centered(
            &self.fonts,
            true,
            22.0,
            total_box.cx(),
            total_box.y + 22.0,
            &total_str,
            RGB_TEXT,
        );
        self.canvas.draw_text_centered(
            &self.fonts,
            true,
            11.5,
            total_box.cx(),
            total_box.y + 44.0,
            s.target_clicks,
            RGB_MUTED,
        );

        self.canvas.draw_text_centered(
            &self.fonts,
            false,
            12.5,
            panel_r.cx(),
            panel_r.y + panel_r.h - 14.0,
            s.target_hint,
            RGB_MUTED,
        );
    }
}
