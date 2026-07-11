#![windows_subsystem = "windows"]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Once;
use chrono::{Datelike, Local, NaiveDate, Weekday};
use eframe::egui;
use egui::{Color32, Pos2, ScrollArea, Vec2};
use rusqlite::Connection;
use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn data_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .unwrap_or_else(|_| format!(r"{}\AppData\Local", std::env::var("USERPROFILE").unwrap_or_default()));
    PathBuf::from(base).join("foreground-logger")
}

fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

fn load_config_lang() -> Option<String> {
    let s = std::fs::read_to_string(config_path()).ok()?;
    let key = "\"language\":\"";
    let start = s.find(key)?;
    let rest = &s[start + key.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn save_config_lang(lang: &str) {
    if let Some(p) = config_path().parent() {
        std::fs::create_dir_all(p).ok();
    }
    std::fs::write(config_path(), format!("{{\"language\":\"{}\"}}", lang)).ok();
}

fn detect_system_language() -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    if lang_id & 0x3ff == 0x04 { "zh".into() } else { "en".into() }
}

struct Trs {
    title: &'static str,
    date_label: &'static str,
    today: &'static str,
    app_label: &'static str,
    active_time: &'static str,
    no_data: &'static str,
    time_header: &'static str,
    process_header: &'static str,
    active_header: &'static str,
    status_fmt: &'static str,
    db_not_found_fmt: &'static str,
    day_names: [&'static str; 7],
    lang_select_title: &'static str,
    lang_select_prompt: &'static str,
    lang_zh: &'static str,
    lang_en: &'static str,
}

const TRS_EN: Trs = Trs {
    title: "Foreground Logger",
    date_label: "Date:",
    today: "Today",
    app_label: "App:",
    active_time: "Active Time",
    no_data: "No data",
    time_header: "Time",
    process_header: "Process",
    active_header: "Active",
    status_fmt: "{} records ({} total)",
    db_not_found_fmt: "DB not found: {}",
    day_names: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    lang_select_title: "Select Language",
    lang_select_prompt: "Please select your preferred language:",
    lang_zh: "中文",
    lang_en: "English",
};

const TRS_ZH: Trs = Trs {
    title: "活动记录",
    date_label: "日期：",
    today: "今天",
    app_label: "应用：",
    active_time: "活跃时间",
    no_data: "暂无数据",
    time_header: "时间",
    process_header: "进程",
    active_header: "状态",
    status_fmt: "{} 条记录（共 {} 条）",
    db_not_found_fmt: "数据库未找到：{}",
    day_names: ["周一", "周二", "周三", "周四", "周五", "周六", "周日"],
    lang_select_title: "选择语言",
    lang_select_prompt: "请选择你偏好的语言：",
    lang_zh: "中文",
    lang_en: "English",
};

fn trs(lang: &str) -> &'static Trs {
    if lang == "zh" { &TRS_ZH } else { &TRS_EN }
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
    full_path: String,
    active_sec: i64,
    angle: f32,
}

struct App {
    records: Vec<Record>,
    sweep: Vec<SweepItem>,
    pie_data: Vec<PieItem>,
    filter_date: NaiveDate,
    filter_app: String,
    status: String,
    total_records: i64,
    day_start: i64,
    day_end: i64,
    zoom_start: f32,
    zoom_end: f32,
    hovered_proc: Option<String>,
    hovered_sweep_rect: Option<egui::Rect>,
    hovered_pie_rect: Option<egui::Rect>,
    calendar_date: NaiveDate,
    show_calendar: bool,
    icon_imgs: HashMap<String, egui::ColorImage>,
    icon_tex: HashMap<String, egui::TextureHandle>,
    lang: String,
    show_lang_picker: bool,
}

impl Default for App {
    fn default() -> Self {
        let detected = detect_system_language();
        let lang = load_config_lang().unwrap_or_else(|| detected.clone());
        let first_run = load_config_lang().is_none();
        let mut app = Self {
            records: Vec::new(),
            sweep: Vec::new(),
            pie_data: Vec::new(),
            filter_date: Local::now().date_naive(),
            filter_app: String::new(),
            status: String::new(),
            total_records: 0,
            day_start: 0,
            day_end: 0,
            zoom_start: 0.0,
            zoom_end: 1.0,
            hovered_proc: None,
            hovered_sweep_rect: None,
            hovered_pie_rect: None,
            calendar_date: Local::now().date_naive(),
            show_calendar: false,
            icon_imgs: HashMap::new(),
            icon_tex: HashMap::new(),
            lang,
            show_lang_picker: first_run,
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
            None => {
                let t = trs(&self.lang);
                self.status = t.db_not_found_fmt.replacen("{}", &data_dir().join("activity.db").display().to_string(), 1);
                return;
            }
        };
        self.load_sweep(&conn);
        self.load_records(&conn);
        self.load_pie(&conn);
    }

    fn load_sweep(&mut self, conn: &Connection) {
        let date_like = format!("{}%", self.filter_date.format("%Y-%m-%d"));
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
        let date_like = format!("{}%", self.filter_date.format("%Y-%m-%d"));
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
        let t = trs(&self.lang);
        let s = t.status_fmt.replacen("{}", &self.records.len().to_string(), 1);
        self.status = s.replacen("{}", &self.total_records.to_string(), 1);
    }

    fn load_pie(&mut self, conn: &Connection) {
        let date_like = format!("{}%", self.filter_date.format("%Y-%m-%d"));
        let mut stmt = match conn.prepare(
            "SELECT process_name, SUM(mouse_active) FROM activity WHERE datetime(timestamp,'unixepoch','localtime') LIKE ?1 AND process_name != '' GROUP BY process_name ORDER BY SUM(mouse_active) DESC LIMIT 10",
        ) {
            Ok(s) => s,
            Err(_) => return,
        };
        let mut total: f32 = 0.0;
        let mut names: Vec<(String, i64)> = Vec::new();
        if let Ok(rows) = stmt.query_map(rusqlite::params![date_like], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        }) {
            for row in rows { if let Ok(r) = row { total += r.1 as f32; names.push(r); } }
        }
        let mut items = Vec::new();
        for (name, sec) in &names {
            let path = conn.query_row(
                "SELECT window_title FROM activity WHERE process_name = ?1 AND window_title != '' LIMIT 1",
                rusqlite::params![name],
                |row| row.get::<_, String>(0),
            ).unwrap_or_default();
            items.push(PieItem { proc_name: name.clone(), full_path: path, active_sec: *sec, angle: (*sec as f32 / total) * 360.0 });
        }
        self.pie_data = items;
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.set_visuals(egui::Visuals::dark());


        static INIT_FONTS: Once = Once::new();
        INIT_FONTS.call_once(|| {
            let mut fonts = egui::FontDefinitions::default();
            for path in &[
                r"C:\Windows\Fonts\msyh.ttc",
                r"C:\Windows\Fonts\msyhbd.ttc",
                r"C:\Windows\Fonts\simsun.ttc",
                r"C:\Windows\Fonts\msyh.ttf",
            ] {
                if let Ok(data) = std::fs::read(path) {
                    fonts.font_data.insert("cjk".into(), egui::FontData::from_owned(data));
                    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                        fonts.families.get_mut(&family).unwrap().push("cjk".into());
                    }
                    break;
                }
            }
            ctx.set_fonts(fonts);
        });

        let t = trs(&self.lang);

        if self.show_lang_picker {
            egui::Window::new(t.lang_select_title)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(t.lang_select_prompt);
                    ui.horizontal(|ui| {
                        if ui.button(t.lang_zh).clicked() {
                            self.lang = "zh".into();
                            save_config_lang("zh");
                            self.show_lang_picker = false;
                        }
                        if ui.button(t.lang_en).clicked() {
                            self.lang = "en".into();
                            save_config_lang("en");
                            self.show_lang_picker = false;
                        }
                    });
                });
        }

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(t.title);
                ui.separator();
                ui.label(t.date_label);
                ui.horizontal(|ui| {
                    ui.scope(|ui| {
                        ui.spacing_mut().button_padding = Vec2::new(2.0, 0.0);
                        if ui.button("◀").clicked() {
                            self.filter_date = self.filter_date.pred_opt().unwrap_or(self.filter_date);
                            self.refresh_data();
                        }
                    });
                    let date_str = self.filter_date.format("%Y-%m-%d").to_string();
                    let btn = egui::Button::new(&date_str).min_size(Vec2::new(90.0, 0.0));
                    if ui.add(btn).clicked() {
                        self.calendar_date = self.filter_date;
                        self.show_calendar = !self.show_calendar;
                    }
                    ui.scope(|ui| {
                        ui.spacing_mut().button_padding = Vec2::new(2.0, 0.0);
                        if ui.button("▶").clicked() {
                            self.filter_date = self.filter_date.succ_opt().unwrap_or(self.filter_date);
                            self.refresh_data();
                        }
                    });
                    if ui.button(t.today).clicked() {
                        self.filter_date = Local::now().date_naive();
                        self.refresh_data();
                    }
                });
                ui.separator();
                ui.label(t.app_label);
                let mut a = self.filter_app.clone();
                if ui.text_edit_singleline(&mut a).changed() {
                    self.filter_app = a; self.refresh_data();
                }
                ui.separator();
                if ui.button("⟳").clicked() { self.refresh_data(); }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let other = if self.lang == "zh" { "English" } else { "中文" };
                    if ui.button(other).clicked() {
                        self.lang = if self.lang == "zh" { "en".into() } else { "zh".into() };
                        save_config_lang(&self.lang);
                    }
                });
            });
        });

        if self.show_calendar {
            let cal_pos = ctx.screen_rect().left_top() + Vec2::new(180.0, 100.0);
            egui::Area::new(egui::Id::new("calendar_popup"))
                .fixed_pos(cal_pos)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_min_width(220.0);
                        self.calendar_ui(ui);
                    });
                });
        }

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
                ui.colored_label(Color32::from_rgb(200, 200, 200), t.active_time);
                ui.separator();
                self.render_pie(ui);
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.render_sweep(ui);
            ui.separator();
            self.render_table(ui);
        });

        if let (Some(sr), Some(pr)) = (self.hovered_sweep_rect, self.hovered_pie_rect) {
            let start = Pos2::new(sr.right(), sr.center().y);
            let end = Pos2::new(pr.left(), pr.center().y);
            let mid_x = (start.x + end.x) / 2.0;
            let painter = egui::Painter::new(ctx.clone(), egui::LayerId::new(egui::Order::Foreground, egui::Id::new("connector")), ctx.screen_rect());
            let stroke = egui::Stroke::new(1.5, Color32::from_rgba_premultiplied(100, 130, 255, 180));
            painter.line_segment([start, Pos2::new(mid_x, start.y)], stroke);
            painter.line_segment([Pos2::new(mid_x, start.y), Pos2::new(mid_x, end.y)], stroke);
            painter.line_segment([Pos2::new(mid_x, end.y), end], stroke);
        }
    }
}

impl App {
    fn render_sweep(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_width();
        let bar_height = 40.0;
        let ruler_height = 18.0;
        let total_height = bar_height + ruler_height;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, total_height), egui::Sense::click_and_drag());
        let bar_rect = egui::Rect::from_min_size(rect.left_top(), Vec2::new(avail, bar_height));
        let ruler_rect = egui::Rect::from_min_size(Pos2::new(rect.left(), rect.top() + bar_height), Vec2::new(avail, ruler_height));

        self.hovered_proc = None;
        self.hovered_sweep_rect = None;
        let mut redraw = false;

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

        painter.rect_filled(bar_rect, 4.0, Color32::from_rgb(25, 25, 28));

        let pie_color_map: std::collections::HashMap<&str, usize> = self.pie_data.iter().enumerate().map(|(i, p)| (p.proc_name.as_str(), i)).collect();
        let inactive_bg = Color32::from_rgb(35, 35, 38);
        let stripe = Color32::from_rgb(55, 55, 60);

        for seg in &self.sweep {
            let sp = seg.offset_pct / 100.0;
            let ep = sp + seg.width_pct / 100.0;
            if ep < self.zoom_start || sp > self.zoom_end { continue; }
            let vs = sp.max(self.zoom_start);
            let ve = ep.min(self.zoom_end);
            let x1 = rect.left() + ((vs - self.zoom_start) / vis_range) * rect.width();
            let x2 = rect.left() + ((ve - self.zoom_start) / vis_range) * rect.width();
            let w = (x2 - x1).max(1.0);
            let seg_rect = egui::Rect::from_min_size(Pos2::new(x1, bar_rect.top()), Vec2::new(w, bar_height));

            if seg.active {
                let color = pie_color_map.get(seg.proc_name.as_str()).map(|&i| pie_colors(i)).unwrap_or(Color32::from_rgb(60, 200, 60));
                painter.rect_filled(seg_rect, 0.0, color);
            } else {
                painter.rect_filled(seg_rect, 0.0, inactive_bg);
                let step = 8.0;
                let h = bar_height;
                let mut lx = seg_rect.left() - h;
                while lx < seg_rect.right() {
                    let cx1 = lx.max(seg_rect.left());
                    let cx2 = (lx + h).min(seg_rect.right());
                    if cx1 < cx2 {
                        let cy1 = seg_rect.bottom() - (cx1 - lx);
                        let cy2 = seg_rect.bottom() - (cx2 - lx);
                        painter.line_segment([Pos2::new(cx1, cy1), Pos2::new(cx2, cy2)], (1.0, stripe));
                    }
                    lx += step;
                }
            }

            if resp.hovered() {
                if let Some(pos) = resp.hover_pos() {
                    if pos.x >= x1 && pos.x <= x2 {
                        self.hovered_proc = Some(seg.proc_name.clone());
                        self.hovered_sweep_rect = Some(seg_rect);
                    }
                }
            }
        }

        // time ruler
        painter.rect_filled(ruler_rect, 0.0, Color32::from_rgb(20, 20, 23));
        let hour_step_mins: i32 = if vis_range > 0.5 { 180 } else if vis_range > 0.2 { 60 } else { 15 };
        for min in (0..1440).step_by(hour_step_mins as usize) {
            let pct = min as f32 / 1440.0;
            if pct < self.zoom_start || pct > self.zoom_end { continue; }
            let x = rect.left() + ((pct - self.zoom_start) / vis_range) * rect.width();
            let h = min as f32 / 60.0;
            if hour_step_mins >= 60 {
                painter.line_segment([Pos2::new(x, ruler_rect.top()), Pos2::new(x, ruler_rect.bottom())], (1.0, Color32::from_rgb(70, 70, 75)));
                painter.text(Pos2::new(x + 2.0, ruler_rect.top() + 1.0), egui::Align2::LEFT_TOP, format!("{:02}:00", h as i32), egui::FontId::proportional(10.0), Color32::from_gray(150));
            } else {
                painter.line_segment([Pos2::new(x, ruler_rect.top() + ruler_height * 0.4), Pos2::new(x, ruler_rect.bottom())], (1.0, Color32::from_rgb(45, 45, 50)));
            }
        }
    }

    fn load_proc_icon(&mut self, path: &str) -> Option<egui::ColorImage> {
        if path.is_empty() { return None; }
        if let Some(img) = self.icon_imgs.get(path) { return Some(img.clone()); }
        let img = unsafe {
            let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            let mut small = HICON::default();
            if ExtractIconExW(PCWSTR(wide.as_ptr()), 0, None, Some(&mut small), 1) == 0 || small.0.is_null() {
                return None;
            }
            let mut ii = ICONINFO::default();
            if GetIconInfo(small, &mut ii).is_err() {
                let _ = DestroyIcon(small); return None;
            }
            let mut bm = std::mem::zeroed::<BITMAP>();
            if GetObjectW(ii.hbmColor, std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 {
                let _ = DeleteObject(ii.hbmColor); let _ = DeleteObject(ii.hbmMask); let _ = DestroyIcon(small);
                return None;
            }
            let w = bm.bmWidth; let h = bm.bmHeight;
            let dc = CreateCompatibleDC(HDC::default());
            if dc.0.is_null() {
                let _ = DeleteObject(ii.hbmColor); let _ = DeleteObject(ii.hbmMask); let _ = DestroyIcon(small);
                return None;
            }
            let old = SelectObject(dc, ii.hbmColor);
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w; bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1; bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB.0;
            let mut pixels = vec![0u8; (w * h * 4) as usize];
            GetDIBits(dc, ii.hbmColor, 0, h as u32, Some(pixels.as_mut_ptr() as *mut _), &mut bmi, DIB_RGB_COLORS);
            let _ = SelectObject(dc, old); let _ = DeleteDC(dc);
            let _ = DeleteObject(ii.hbmColor); let _ = DeleteObject(ii.hbmMask); let _ = DestroyIcon(small);
            let rgba: Vec<Color32> = pixels.chunks_exact(4).map(|b| Color32::from_rgba_premultiplied(b[2], b[1], b[0], b[3])).collect();
            egui::ColorImage { size: [w as usize, h as usize], pixels: rgba }
        };
        self.icon_imgs.insert(path.to_string(), img.clone());
        Some(img)
    }

    fn render_pie(&mut self, ui: &mut egui::Ui) {
        if self.pie_data.is_empty() {
            let t = trs(&self.lang);
            ui.label(t.no_data);
            return;
        }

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

        ui.add_space(4.0);
        let total_sec: i64 = self.pie_data.iter().map(|x| x.active_sec).sum();
        let items = self.pie_data.clone();
        let mut stale = false;
        let hovered = self.hovered_proc.clone();
        self.hovered_pie_rect = None;
        ScrollArea::vertical().max_height(ui.available_height()).show(ui, |ui| {
            for (i, item) in items.iter().enumerate() {
                let is_hovered = hovered.as_deref() == Some(&item.proc_name);
                let res = ui.horizontal(|ui| {
                    ui.set_min_height(20.0);
                    let (_, ir) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), egui::Sense::hover());
                    if let Some(img) = self.load_proc_icon(&item.full_path) {
                        if !self.icon_tex.contains_key(&item.proc_name) {
                            let tex = ui.ctx().load_texture(&format!("icon_{}", item.proc_name), img, egui::TextureOptions::NEAREST);
                            self.icon_tex.insert(item.proc_name.clone(), tex);
                        }
                        if let Some(tex) = self.icon_tex.get(&item.proc_name) {
                            ui.add(egui::Image::new(&*tex).max_size(Vec2::splat(16.0)));
                        }
                    } else {
                        stale = true;
                        ui.painter().circle_filled(ir.rect.center(), 4.0, pie_colors(i));
                    }
                    let pct = if total_sec > 0 { item.active_sec as f64 / total_sec as f64 * 100.0 } else { 0.0 };
                    let label = if item.proc_name.len() > 16 {
                        format!("{}… {:.1}%", &item.proc_name[..15], pct)
                    } else {
                        format!("{} {:.1}%", item.proc_name, pct)
                    };
                    ui.label(egui::RichText::new(label).size(11.0));
                });
                if is_hovered {
                    let row_rect = res.response.rect;
                    ui.painter().rect_filled(row_rect, 0.0, Color32::from_rgba_premultiplied(100, 130, 255, 40));
                    self.hovered_pie_rect = Some(row_rect);
                }
            }
        });
        if stale {
            self.icon_tex.clear();
        }
    }

    fn calendar_ui(&mut self, ui: &mut egui::Ui) {
        let t = trs(&self.lang);
        ui.horizontal(|ui| {
            if ui.button("<").clicked() {
                let m = self.calendar_date.month();
                if m == 1 {
                    self.calendar_date = NaiveDate::from_ymd_opt(self.calendar_date.year() - 1, 12, 1).unwrap();
                } else {
                    self.calendar_date = NaiveDate::from_ymd_opt(self.calendar_date.year(), m - 1, 1).unwrap();
                }
            }
            ui.strong(self.calendar_date.format("%Y %B").to_string());
            if ui.button(">").clicked() {
                let m = self.calendar_date.month();
                if m == 12 {
                    self.calendar_date = NaiveDate::from_ymd_opt(self.calendar_date.year() + 1, 1, 1).unwrap();
                } else {
                    self.calendar_date = NaiveDate::from_ymd_opt(self.calendar_date.year(), m + 1, 1).unwrap();
                }
            }
        });
        ui.separator();

        egui::Grid::new("cal_grid").striped(false).min_col_width(28.0).show(ui, |ui| {
            for d in &t.day_names {
                ui.label(egui::RichText::new(*d).size(10.0).color(Color32::GRAY));
            }
            ui.end_row();

            let year = self.calendar_date.year();
            let month = self.calendar_date.month();
            let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
            let last = if month == 12 {
                NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap()
            } else {
                NaiveDate::from_ymd_opt(year, month + 1, 1).unwrap()
            }.pred_opt().unwrap();
            let first_col = match first.weekday() {
                Weekday::Mon => 0, Weekday::Tue => 1, Weekday::Wed => 2,
                Weekday::Thu => 3, Weekday::Fri => 4, Weekday::Sat => 5, Weekday::Sun => 6,
            };
            let mut day = first.day();

            for _ in 0..first_col {
                ui.label("");
            }

            loop {
                let is_selected = NaiveDate::from_ymd_opt(year, month, day) == Some(self.filter_date);
                let is_today = NaiveDate::from_ymd_opt(year, month, day) == Some(Local::now().date_naive());
                let label = if is_selected {
                    egui::RichText::new(day.to_string()).color(Color32::from_rgb(80, 200, 255))
                } else if is_today {
                    egui::RichText::new(day.to_string()).color(Color32::from_rgb(255, 200, 80))
                } else {
                    egui::RichText::new(day.to_string())
                };
                let btn = egui::Button::new(label).min_size(Vec2::new(28.0, 22.0)).frame(false);
                if ui.add(btn).clicked() {
                    if let Some(d) = NaiveDate::from_ymd_opt(year, month, day) {
                        self.filter_date = d;
                        self.show_calendar = false;
                        self.refresh_data();
                    }
                }

                if day == last.day() { break; }
                day += 1;
                if (first_col + day as u32 - first.day()) % 7 == 0 {
                    ui.end_row();
                }
            }
        });
    }

    fn render_table(&self, ui: &mut egui::Ui) {
        let t = trs(&self.lang);
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("grid").striped(true).min_col_width(80.0).show(ui, |ui| {
                ui.colored_label(Color32::WHITE, t.time_header);
                ui.colored_label(Color32::WHITE, t.process_header);
                ui.colored_label(Color32::WHITE, t.active_header);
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
        vsync: false,
        ..Default::default()
    }, Box::new(|_| Box::new(App::default())));
}
