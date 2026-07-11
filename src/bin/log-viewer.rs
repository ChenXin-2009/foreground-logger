#![windows_subsystem = "windows"]

use chrono::Local;
use eframe::egui;
use egui::{Color32, Pos2, ScrollArea, Vec2};
use rusqlite::Connection;
use std::path::PathBuf;

fn data_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .unwrap_or_else(|_| format!(r"{}\AppData\Local", std::env::var("USERPROFILE").unwrap_or_default()));
    PathBuf::from(base).join("foreground-logger")
}

fn pie_colors(i: usize) -> Color32 {
    const P: [Color32; 12] = [
        Color32::from_rgb(66, 133, 244),
        Color32::from_rgb(234, 67, 53),
        Color32::from_rgb(251, 188, 4),
        Color32::from_rgb(52, 168, 83),
        Color32::from_rgb(154, 81, 230),
        Color32::from_rgb(251, 128, 172),
        Color32::from_rgb(0, 188, 212),
        Color32::from_rgb(255, 152, 0),
        Color32::from_rgb(96, 125, 139),
        Color32::from_rgb(158, 206, 106),
        Color32::from_rgb(188, 170, 164),
        Color32::from_rgb(233, 87, 63),
    ];
    P[i % P.len()]
}

#[derive(Clone)]
struct Record {
    ts_sec: i64,
    proc_name: String,
    active: bool,
}

#[derive(Clone)]
struct SweepItem {
    offset_pct: f32,
    width_pct: f32,
    active: bool,
    proc_name: String,
}

#[derive(Clone)]
struct PieItem {
    proc_name: String,
    active_sec: i64,
    angle: f32,
}

struct App {
    records: Vec<Record>,
    sweep: Vec<SweepItem>,
    pie_data: Vec<PieItem>,
    filter_date: String,
    filter_app: String,
    status: String,
    total_records: i64,
    day_start: i64,
    day_end: i64,
    zoom_start: f32,
    zoom_end: f32,
    hovered_proc: Option<String>,
}

impl Default for App {
    fn default() -> Self {
        let mut app = Self {
            records: Vec::new(),
            sweep: Vec::new(),
            pie_data: Vec::new(),
            filter_date: Local::now().format("%Y-%m-%d").to_string(),
            filter_app: String::new(),
            status: String::new(),
            total_records: 0,
            day_start: 0,
            day_end: 0,
            zoom_start: 0.0,
            zoom_end: 1.0,
            hovered_proc: None,
        };
        app.refresh_data();
        app
    }
}

impl App {
    fn open_db(&self) -> Option<Connection> {
        let p = data_dir().join("activity.db");
        if p.exists() { Connection::open(&p).ok() } else { None }
    }

    fn refresh_data(&mut self) {
        self.zoom_start = 0.0;
        self.zoom_end = 1.0;
        let conn = match self.open_db() {
            Some(c) => c,
            None => { self.status = format!("DB not found: {}", data_dir().join("activity.db").display()); return; }
        };
        self.load_sweep(&conn);
        self.load_records(&conn);
        self.load_pie(&conn);
    }

    fn load_sweep(&mut self, conn: &Connection) {
        let date_like = format!("{}%", self.filter_date.replace('\'', "''"));
        let (min_ts, max_ts, total): (i64, i64, i64) = match conn.query_row(
            "SELECT COALESCE(MIN(timestamp),0), COALESCE(MAX(timestamp),0), COUNT(*) FROM activity WHERE datetime(timestamp,'unixepoch','localtime') LIKE ?1",
            rusqlite::params![date_like],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ) {
            Ok(r) => r,
            Err(_) => { self.sweep.clear(); return; }
        };
        self.total_records = total;
        if total == 0 { self.sweep.clear(); return; }
        self.day_start = min_ts / 86400 * 86400;
        self.day_end = self.day_start + 86400;

        let mut stmt = match conn.prepare(
            "SELECT timestamp, process_name, mouse_active FROM activity WHERE datetime(timestamp,'unixepoch','localtime') LIKE ?1 ORDER BY id ASC",
        ) {
            Ok(s) => s,
            Err(_) => { self.sweep.clear(); return; }
        };

        let mut v: Vec<SweepItem> = Vec::new();
        if let Ok(rows) = stmt.query_map(rusqlite::params![date_like], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, i32>(2)? == 1))
        }) {
            let mut batch_start = min_ts;
            let mut batch_active = false;
            let mut batch_proc = String::new();
            let mut first = true;
            for row in rows {
                if let Ok((ts, proc, act)) = row {
                    if first {
                        batch_start = ts; batch_active = act; batch_proc = proc; first = false; continue;
                    }
                    if proc != batch_proc || act != batch_active {
                        let s = (batch_start - self.day_start) as f32 / 86400.0;
                        let e = (ts - self.day_start) as f32 / 86400.0;
                        v.push(SweepItem { offset_pct: s * 100.0, width_pct: (e - s).max(0.001) * 100.0, active: batch_active, proc_name: batch_proc.clone() });
                        batch_start = ts; batch_active = act; batch_proc = proc;
                    }
                }
            }
            let s = (batch_start - self.day_start) as f32 / 86400.0;
            let e = (max_ts - self.day_start) as f32 / 86400.0;
            v.push(SweepItem { offset_pct: s * 100.0, width_pct: (e - s).max(0.001) * 100.0, active: batch_active, proc_name: batch_proc.clone() });
        }
        self.sweep = v;
    }

    fn load_records(&mut self, conn: &Connection) {
        let date_like = format!("{}%", self.filter_date.replace('\'', "''"));
        let app_like = format!("%{}%", self.filter_app.replace('\'', "''"));
        let (sql, pv): (String, Vec<String>) = if self.filter_app.is_empty() {
            ("SELECT timestamp,process_name,mouse_active FROM activity WHERE datetime(timestamp,'unixepoch','localtime') LIKE ?1 ORDER BY id DESC LIMIT 5000".into(), vec![date_like])
        } else {
            ("SELECT timestamp,process_name,mouse_active FROM activity WHERE datetime(timestamp,'unixepoch','localtime') LIKE ?1 AND process_name LIKE ?2 ORDER BY id DESC LIMIT 5000".into(), vec![date_like, app_like])
        };
        let mut stmt = match conn.prepare(&sql) {
            Ok(s) => s,
            Err(e) => { self.status = format!("Query error: {}", e); return; }
        };
        let v = {
            let refs: Vec<&dyn rusqlite::types::ToSql> = pv.iter().map(|s| s as &dyn rusqlite::types::ToSql).collect();
            let mut v = Vec::new();
            if let Ok(rows) = stmt.query_map(refs.as_slice(), |row| {
                Ok(Record { ts_sec: row.get(0)?, proc_name: row.get(1)?, active: row.get::<_, i32>(2)? == 1 })
            }) {
                for row in rows { if let Ok(r) = row { v.push(r); } }
            }
            v
        };
        self.records = v;
        self.status = format!("{} records ({} total)", self.records.len(), self.total_records);
    }

    fn load_pie(&mut self, conn: &Connection) {
        let date_like = format!("{}%", self.filter_date.replace('\'', "''"));
        let mut stmt = match conn.prepare(
            "SELECT process_name, SUM(mouse_active) FROM activity WHERE datetime(timestamp,'unixepoch','localtime') LIKE ?1 GROUP BY process_name ORDER BY SUM(mouse_active) DESC LIMIT 10",
        ) {
            Ok(s) => s,
            Err(_) => return,
        };
        let mut total: f32 = 0.0;
        let mut items: Vec<(String, i64)> = Vec::new();
        if let Ok(rows) = stmt.query_map(rusqlite::params![date_like], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        }) {
            for row in rows { if let Ok(r) = row { total += r.1 as f32; items.push(r); } }
        }
        let mut angles = Vec::new();
        for (name, sec) in &items {
            angles.push(PieItem { proc_name: name.clone(), active_sec: *sec, angle: (*sec as f32 / total) * 360.0 });
        }
        self.pie_data = angles;
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.set_visuals(egui::Visuals::dark());

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Foreground Logger");
                ui.separator();
                ui.label("Date:");
                let mut d = self.filter_date.clone();
                if ui.text_edit_singleline(&mut d).changed() {
                    self.filter_date = d; self.refresh_data();
                }
                ui.separator();
                ui.label("App:");
                let mut a = self.filter_app.clone();
                if ui.text_edit_singleline(&mut a).changed() {
                    self.filter_app = a; self.refresh_data();
                }
                ui.separator();
                if ui.button("⟳").clicked() { self.refresh_data(); }
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                if let Some(ref p) = self.hovered_proc {
                    ui.separator();
                    ui.colored_label(Color32::from_rgb(200, 200, 80), p);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(data_dir().join("activity.db").display().to_string()).size(10.0).color(Color32::GRAY));
                });
            });
        });

        egui::SidePanel::right("pie")
            .resizable(false)
            .min_width(200.0)
            .show(ctx, |ui| {
                ui.colored_label(Color32::from_rgb(200, 200, 200), "Active Time");
                ui.separator();
                self.render_pie(ui);
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.render_sweep(ui);
            ui.separator();
            self.render_table(ui);
        });
    }
}

impl App {
    fn render_sweep(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_width();
        let height: f32 = 40.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, height), egui::Sense::click_and_drag());

        self.hovered_proc = None;
        let mut redraw = false;

        // zoom / pan
        if resp.hovered() {
            let scroll = ui.input(|i| i.raw_scroll_delta);
            if scroll.y != 0.0 {
                if let Some(pos) = resp.hover_pos() {
                    let cursor_x = (pos.x - rect.left()) / rect.width();
                    let cursor_day_pct = self.zoom_start + cursor_x * (self.zoom_end - self.zoom_start);
                    let range = self.zoom_end - self.zoom_start;
                    let factor = 1.0 - scroll.y * 0.005;
                    let new_range = (range * factor).clamp(0.005, 1.0);
                    let rel = (cursor_day_pct - self.zoom_start) / range;
                    self.zoom_start = (cursor_day_pct - rel * new_range).clamp(0.0, 1.0 - new_range);
                    self.zoom_end = self.zoom_start + new_range;
                    redraw = true;
                }
            }
            if resp.dragged_by(egui::PointerButton::Primary) {
                if resp.hover_pos().is_some() {
                    let delta = resp.drag_delta().x / rect.width() * (self.zoom_end - self.zoom_start);
                    self.zoom_start = (self.zoom_start - delta).clamp(0.0, 1.0 - (self.zoom_end - self.zoom_start));
                    self.zoom_end = self.zoom_start + (self.zoom_end - self.zoom_start);
                    redraw = true;
                }
            }
        }
        if redraw { ui.ctx().request_repaint(); }

        let painter = ui.painter();
        let vis_range = self.zoom_end - self.zoom_start;

        // bg
        painter.rect_filled(rect, 4.0, Color32::from_rgb(25, 25, 28));

        // segments
        for seg in &self.sweep {
            let sp = seg.offset_pct / 100.0;
            let ep = sp + seg.width_pct / 100.0;
            if ep < self.zoom_start || sp > self.zoom_end { continue; }
            let vs = sp.max(self.zoom_start);
            let ve = ep.min(self.zoom_end);
            let x1 = rect.left() + ((vs - self.zoom_start) / vis_range) * rect.width();
            let x2 = rect.left() + ((ve - self.zoom_start) / vis_range) * rect.width();
            let w = (x2 - x1).max(1.0);
            let c = if seg.active { Color32::from_rgb(60, 200, 60) } else { Color32::from_rgb(200, 50, 50) };
            painter.rect_filled(egui::Rect::from_min_size(Pos2::new(x1, rect.top()), Vec2::new(w, rect.height())), 0.0, c);

            // hover detection
            if resp.hovered() {
                if let Some(pos) = resp.hover_pos() {
                    if pos.x >= x1 && pos.x <= x2 {
                        self.hovered_proc = Some(seg.proc_name.clone());
                    }
                }
            }
        }

        // hour markers
        let hour_step_mins: i32 = if vis_range > 0.5 { 180 } else if vis_range > 0.2 { 60 } else { 15 };
        for min in (0..1440).step_by(hour_step_mins as usize) {
            let h = min as f32 / 60.0;
            if h < self.zoom_start || h > self.zoom_end { continue; }
            let x = rect.left() + ((h - self.zoom_start) / vis_range) * rect.width();
            if hour_step_mins >= 60 {
                painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], (1.0, Color32::from_rgb(70, 70, 75)));
                painter.text(Pos2::new(x + 2.0, rect.top() + 2.0), egui::Align2::LEFT_TOP, format!("{:02}:00", h as i32), egui::FontId::proportional(10.0), Color32::from_gray(150));
            } else {
                painter.line_segment([Pos2::new(x, rect.top() + rect.height() * 0.5), Pos2::new(x, rect.bottom())], (1.0, Color32::from_rgb(45, 45, 50)));
            }
        }
    }

    fn render_pie(&self, ui: &mut egui::Ui) {
        if self.pie_data.is_empty() { ui.label("No data"); return; }

        let radius = ui.available_width().min(180.0) / 2.0 - 10.0;
        let (_pid, pr) = ui.allocate_space(Vec2::new(radius * 2.0 + 20.0, radius * 2.0 + 20.0));
        let cx = pr.center().x;
        let cy = pr.top() + radius + 10.0;

        let painter = ui.painter();
        let mut start_angle = -90.0_f32.to_radians();

        for (i, item) in self.pie_data.iter().enumerate() {
            let sweep = item.angle.to_radians();
            if sweep < 0.001 { continue; }
            let end_angle = start_angle + sweep;
            let color = pie_colors(i);

            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(Pos2::new(cx, cy), color);
            let segs = (sweep * 100.0).ceil() as i32;
            for j in 0..=segs {
                let a = start_angle + sweep * (j as f32 / segs as f32);
                mesh.colored_vertex(Pos2::new(cx + radius * a.cos(), cy + radius * a.sin()), color);
            }
            for j in 0..segs {
                mesh.add_triangle(0, j as u32 + 1, j as u32 + 2);
            }
            painter.add(egui::Shape::Mesh(mesh));

            // thin stroke outline
            if segs > 2 {
                let mut pts = Vec::with_capacity((segs + 1) as usize);
                for j in 0..=segs {
                    let a = start_angle + sweep * (j as f32 / segs as f32);
                    pts.push(Pos2::new(cx + radius * a.cos(), cy + radius * a.sin()));
                }
                painter.add(egui::Shape::line(pts, egui::Stroke::new(1.0, color.gamma_multiply(0.7))));
            }

            start_angle = end_angle;
        }

        // legend
        let mut li = pr.bottom() + 5.0;
        for (i, item) in self.pie_data.iter().enumerate() {
            let pct = if self.pie_data.iter().map(|x| x.active_sec).sum::<i64>() > 0 {
                item.active_sec as f64 / self.pie_data.iter().map(|x| x.active_sec).sum::<i64>() as f64 * 100.0
            } else { 0.0 };
            let short = if item.proc_name.len() > 18 { format!("{}…", &item.proc_name[..17]) } else { item.proc_name.clone() };
            painter.text(Pos2::new(pr.left(), li), egui::Align2::LEFT_TOP, format!("● {} {:.1}%", short, pct), egui::FontId::proportional(11.0), pie_colors(i));
            li += 18.0;
            if li > pr.bottom() + 200.0 { break; }
        }
    }

    fn render_table(&self, ui: &mut egui::Ui) {
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("grid").striped(true).min_col_width(80.0).show(ui, |ui| {
                ui.colored_label(Color32::WHITE, "Time");
                ui.colored_label(Color32::WHITE, "Process");
                ui.colored_label(Color32::WHITE, "Active");
                ui.end_row();

                for rec in &self.records {
                    let dt = chrono::DateTime::from_timestamp(rec.ts_sec, 0)
                        .map(|d| d.with_timezone(&Local).format("%Y-%m-%d %H:%M:%S").to_string())
                        .unwrap_or_else(|| rec.ts_sec.to_string());
                    let (bg, dot, dc) = if rec.active {
                        (Color32::from_rgb(45, 70, 45), "●", Color32::from_rgb(80, 220, 80))
                    } else {
                        (Color32::from_rgb(70, 45, 45), "○", Color32::from_rgb(220, 80, 80))
                    };
                    ui.colored_label(bg, "");
                    ui.colored_label(Color32::WHITE, &dt);
                    ui.colored_label(Color32::WHITE, &rec.proc_name);
                    ui.colored_label(dc, dot);
                    ui.end_row();
                }
            });
        });
    }
}

fn main() {
    let _ = eframe::run_native("Foreground Logger", eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size(Vec2::new(1100.0, 650.0)),
        ..Default::default()
    }, Box::new(|_| Box::new(App::default())));
}
