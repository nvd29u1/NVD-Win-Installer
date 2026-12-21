// NVD Toolkit v17 — Cai Windows tu dong ngay tu Windows dang chay (khong can USB), by NVD.
// Giao dien: kieu wizard "Step X of N" nen tim NVD (tu ban v16).
// Chuc nang: chon ISO/WIM/ESD + phien ban; Dien nhanh tai khoan hoac dung unattend.xml rieng
// (tool kiem tra + bo sung phan bat buoc); toi uu khi cai (chan tu ma hoa o, go Copilot/Teams/
// Outlook moi, bo OneDrive, tat Fast Startup, bat .NET 3.5, sao luu + nap driver, giu Wi-Fi);
// cai them ung dung tu Ninite + UltraViewer khi vao Win moi; tu tao phan vung tam (thu nho C:)
// khi khong co o nao du cho; don dep file tam + muc khoi dong; giu / xoa phan vung tam sau cai.
// Khong co tinh nang kich hoat Windows/Office, khong KMS, khong be khoa.

#![windows_subsystem = "windows"]

mod cleanup;
mod ninite_catalog;
mod prepare;
mod source;
mod sys;
mod unattend;

use eframe::egui;
use std::collections::BTreeSet;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

use prepare::{LocationCheck, Options};
use source::SourceInfo;
use sys::*;
use unattend::{Locale, Report};

pub const POSTINSTALL_PS1: &str = include_str!("../assets/nvd_postinstall.ps1");
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Hien thi gon: 17.0.0 -> 17, 17.4.0 -> 17.4
fn version_short() -> String {
    let mut v = VERSION.to_string();
    while v.ends_with(".0") {
        v.truncate(v.len() - 2);
    }
    v
}

const PLUM: egui::Color32 = egui::Color32::from_rgb(11, 30, 19); // nen Doctor Doom xanh den
const PLUM_DARK: egui::Color32 = egui::Color32::from_rgb(6, 18, 11);
const YELLOW: egui::Color32 = egui::Color32::from_rgb(255, 220, 80);
const GREEN: egui::Color32 = egui::Color32::from_rgb(76, 175, 80);
const RED: egui::Color32 = egui::Color32::from_rgb(220, 40, 60);
const SOFT: egui::Color32 = egui::Color32::from_rgb(190, 230, 205);

pub enum Msg {
    Log(String),
    Progress { pct: f32, label: String },
    Source(Result<SourceInfo, String>),
    Locale(Locale),
    Locations(LocationCheck),
    Prepared { ok: bool, msg: String },
    Leftovers(cleanup::Leftovers),
    CleanDone(String),
    BlOff(String),
    DownloadDone { ok: bool, path: String, msg: String },
}

struct App {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    logo: Option<egui::TextureHandle>,
    log: String,
    step: usize,
    job_active: bool,
    progress: f32,
    progress_label: String,
    show_progress: bool,
    is_admin: bool,
    is_winpe: bool,
    uefi: bool,

    // B1 nguon
    src_path: String,
    src_last: String,
    src_status: String,
    src_busy: bool,
    src: Option<SourceInfo>,
    edition_sel: usize,
    dl_url: String,
    dl_status: String,
    dl_active: bool,
    dl_pct: f32,

    // B2 tai khoan
    method_file: bool,
    user: String,
    pass: String,
    show_pass: bool,
    pc_name: String,
    una_path: String,
    una_bytes: Vec<u8>,
    una_report: Option<Report>,
    locale: Locale,

    // B3 toi uu
    block_encrypt: bool,
    remove_bloat: bool,
    no_onedrive: bool,
    no_fast_startup: bool,
    netfx3: bool,
    backup_drivers: bool,
    keep_wifi: bool,
    ultraviewer: bool,
    ultra_password: String,
    tg_token: String,
    tg_chat: String,

    // B4 Ninite + ung dung Viet Nam ngoai Ninite
    evkey: bool,
    unikey: bool,
    zalo: bool,
    apps: BTreeSet<String>,
    app_filter: String,

    // B5
    loc: Option<LocationCheck>,
    loc_busy: bool,
    loc_sel: usize,
    auto_reboot: bool,
    reboot_delay: String,
    confirm_open: bool,
    prepared: Option<bool>,

    // Don dep
    cleanup_open: bool,
    after_setup: bool,
    leftovers: Option<cleanup::Leftovers>,
    cleanup_busy: bool,
    cleanup_msg: String,
    rm_part_confirm: bool,
    clean_done_at: Option<std::time::Instant>,
}

impl App {
    fn settings_path() -> std::path::PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join("nvd_toolkit_settings.json")))
            .unwrap_or_else(|| std::path::PathBuf::from("nvd_toolkit_settings.json"))
    }

    fn load_settings(&mut self) {
        let Ok(txt) = std::fs::read_to_string(Self::settings_path()) else { return };
        let get = |key: &str| -> Option<String> {
            let pat = format!("\"{}\": \"", key);
            let start = txt.find(&pat)? + pat.len();
            let end = txt[start..].find('"')? + start;
            Some(txt[start..end].to_string())
        };
        if let Some(v) = get("tg_token") { if !v.is_empty() { self.tg_token = v; } }
        if let Some(v) = get("tg_chat") { if !v.is_empty() { self.tg_chat = v; } }
        if let Some(v) = get("ultra_password") { if !v.is_empty() && v != "11111111" { self.ultra_password = v; } }
    }

    fn save_settings(&self) {
        let esc = |v: &str| v.replace('\\', "\\\\").replace('"', "");
        let txt = format!(
            "{{\n  \"tg_token\": \"{}\",\n  \"tg_chat\": \"{}\",\n  \"ultra_password\": \"{}\"\n}}\n",
            esc(self.tg_token.trim()),
            esc(self.tg_chat.trim()),
            esc(self.ultra_password.trim())
        );
        let _ = std::fs::write(Self::settings_path(), txt);
    }

    fn new(after_setup: bool) -> Self {
        let (tx, rx) = channel();
        let is_winpe = is_winpe();
        let mut app = App {
            tx,
            rx,
            logo: None,
            log: format!("NVD Toolkit v{} đã sẵn sàng.\n", VERSION),
            step: 0,
            job_active: false,
            progress: 0.0,
            progress_label: "Sẵn sàng.".into(),
            show_progress: false,
            is_admin: is_admin(),
            is_winpe,
            uefi: true,
            src_path: String::new(),
            src_last: String::new(),
            src_status: "Chọn file ISO / WIM / ESD của Windows 10 hoặc 11.".into(),
            src_busy: false,
            src: None,
            edition_sel: 0,
            dl_url: String::new(),
            dl_status: String::new(),
            dl_active: false,
            dl_pct: 0.0,
            method_file: false,
            user: "NVD".into(),
            pass: String::new(),
            show_pass: false,
            pc_name: "NVD-PC".into(),
            una_path: String::new(),
            una_bytes: Vec::new(),
            una_report: None,
            locale: Locale::default(),
            block_encrypt: true,
            remove_bloat: true,
            no_onedrive: false,
            no_fast_startup: true,
            netfx3: false,
            backup_drivers: true,
            keep_wifi: true,
            ultraviewer: true,
            ultra_password: "".to_string(),
            tg_token: "".to_string(),
            tg_chat: "".to_string(),
            evkey: false,
            unikey: false,
            zalo: false,
            apps: BTreeSet::new(),
            app_filter: String::new(),
            loc: None,
            loc_busy: false,
            loc_sel: 0,
            auto_reboot: true,
            reboot_delay: "15".into(),
            confirm_open: false,
            prepared: None,
            cleanup_open: after_setup,
            after_setup,
            leftovers: None,
            cleanup_busy: false,
            cleanup_msg: String::new(),
            rm_part_confirm: false,
            clean_done_at: None,
        };
        app.load_settings();
        app.uefi = is_uefi();
        let tx = app.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Msg::Locale(unattend::current_locale()));
        });
        app.log.push_str(&format!(
            "Quyền quản trị viên: {}. Khởi động: {}.\n",
            if app.is_admin { "CÓ" } else { "CHƯA CÓ — chạy lại bằng Run as administrator" },
            if app.uefi { "UEFI" } else { "Legacy BIOS" }
        ));
        if after_setup {
            app.cleanup_busy = true;
            app.cleanup_msg = "Đang tự dọn file cài tạm và file log...".into();
            let tx = app.tx.clone();
            thread::spawn(move || {
                let exe_dir = cleanup::read_exe_dir_from_config();
                let exe_name = cleanup::read_exe_name_from_config();
                let m = cleanup::auto_clean_after_setup(&exe_dir, &exe_name);
                let _ = tx.send(Msg::CleanDone(m));
            });
        }
        app
    }

    fn edition(&self) -> Option<source::Edition> {
        self.src.as_ref().and_then(|s| s.editions.get(self.edition_sel).cloned())
    }

    fn arch(&self) -> String {
        self.edition().map(|e| e.arch).unwrap_or_else(|| "amd64".into())
    }

    fn check_source(&mut self) {
        let p = self.src_path.trim().to_string();
        if p.is_empty() {
            return;
        }
        self.src_busy = true;
        self.src = None;
        self.src_status = "Đang đọc bộ cài (mount ISO chỉ đọc)...".into();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Msg::Source(source::inspect(&p)));
        });
    }

    fn recheck_unattend(&mut self) {
        if self.una_bytes.is_empty() {
            self.una_report = None;
            return;
        }
        self.una_report = Some(unattend::check_and_patch(&self.una_bytes, &self.arch(), &self.locale));
    }

    fn check_locations(&mut self) {
        if self.loc_busy {
            return;
        }
        self.loc_busy = true;
        self.loc = None;
        let o = self.options();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Msg::Locations(prepare::check_locations(&o)));
        });
    }

    fn scan_leftovers(&mut self) {
        self.cleanup_busy = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Msg::Leftovers(cleanup::scan()));
        });
    }

    fn options(&self) -> Options {
        self.save_settings();
        let edition = self.edition().unwrap_or_default();
        let xml = if self.method_file {
            self.una_report.as_ref().filter(|r| r.ok).map(|r| r.xml.clone()).unwrap_or_default()
        } else {
            unattend::quick_fill(&self.user, &self.pass, &self.pc_name, &edition.arch, &self.locale)
        };
        let location = self
            .loc
            .as_ref()
            .and_then(|l| l.choices.get(self.loc_sel))
            .map(|c| c.loc.clone())
            .unwrap_or_default();
        Options {
            source: self.src.clone().unwrap_or_default(),
            edition,
            unattend_xml: xml,
            block_encrypt: self.block_encrypt,
            remove_bloat: self.remove_bloat,
            no_onedrive: self.no_onedrive,
            no_fast_startup: self.no_fast_startup,
            netfx3: self.netfx3,
            backup_drivers: self.backup_drivers,
            keep_wifi: self.keep_wifi,
            ultraviewer: self.ultraviewer,
            ultra_password: self.ultra_password.trim().to_string(),
            tg_token: self.tg_token.trim().to_string(),
            tg_chat: self.tg_chat.trim().to_string(),
            evkey: self.evkey,
            unikey: self.unikey,
            zalo: self.zalo,
            ninite: self.apps.iter().cloned().collect(),
            location,
            auto_reboot: self.auto_reboot,
            reboot_delay: self.reboot_delay.trim().parse().unwrap_or(15).clamp(0, 600),
        }
    }

    fn step_ok(&self, step: usize) -> Result<(), String> {
        match step {
            0 => {
                if self.src_busy {
                    return Err("Đang đọc bộ cài...".into());
                }
                match &self.src {
                    Some(s) if !s.editions.is_empty() => Ok(()),
                    _ => Err("Chọn file ISO / WIM / ESD hợp lệ trước.".into()),
                }
            }
            1 => {
                if self.method_file {
                    match &self.una_report {
                        Some(r) if r.ok => Ok(()),
                        Some(r) => Err(format!("File unattend.xml không dùng được: {}", r.error)),
                        None => Err("Chọn file unattend.xml, hoặc dùng \"Điền nhanh\".".into()),
                    }
                } else {
                    unattend::valid_user_name(&self.user)?;
                    unattend::valid_computer_name(&self.pc_name)?;
                    Ok(())
                }
            }
            2 | 3 => Ok(()),
            4 => {
                if !self.is_admin {
                    return Err("Cần chạy bằng quyền quản trị viên (Run as administrator).".into());
                }
                if self.is_winpe {
                    return Err("Đang ở WinPE — bản này cài từ Windows đang chạy.".into());
                }
                match &self.loc {
                    None => Err("Đang kiểm tra ổ đĩa...".into()),
                    Some(l) if l.choices.is_empty() => Err(l.problems.first().cloned().unwrap_or_else(|| "Không có nơi chứa file cài tạm.".into())),
                    Some(l) if matches!(l.c_bitlocker, Some(BlState::On) | Some(BlState::Busy(_))) => Err(l.problems.first().cloned().unwrap_or_default()),
                    Some(_) => Ok(()),
                }
            }
            _ => Ok(()),
        }
    }

    fn start(&mut self) {
        self.recheck_unattend();
        let o = self.options();
        if o.unattend_xml.is_empty() {
            self.log.push_str("LỖI: unattend.xml trống.\n");
            return;
        }
        self.job_active = true;
        self.prepared = None;
        self.progress = 0.0;
        self.progress_label = "Bắt đầu chuẩn bị...".into();
        self.log = format!("NVD Toolkit v{} — bắt đầu chuẩn bị cài Windows.\n", VERSION);
        self.show_progress = true;
        self.step = 5;
        prepare::run(o, self.tx.clone());
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Log(m) => {
                self.log.push_str(&m);
                self.log.push('\n');
                append_tool_log(&m);
            }
            Msg::Progress { pct, label } => {
                if self.dl_active {
                    self.dl_pct = pct;
                    self.dl_status = label;
                } else {
                    self.progress = pct.clamp(0.0, 1.0);
                    self.progress_label = label;
                }
            }
            Msg::Source(r) => {
                self.src_busy = false;
                match r {
                    Ok(s) => {
                        // Mac dinh chon ban Pro neu co
                        self.edition_sel = s.editions.iter().position(|e| e.name.to_lowercase().ends_with(" pro")).unwrap_or(0);
                        self.src_status = format!("{} — {} phiên bản, {} ({}).", s.image_kind, s.editions.len(), fmt_size(s.image_size), if s.sxs.is_empty() { "không có gói .NET 3.5" } else { "có gói .NET 3.5" });
                        self.log.push_str(&format!("Đọc bộ cài xong: {}\n", self.src_status));
                        self.src = Some(s);
                        self.recheck_unattend();
                    }
                    Err(e) => {
                        self.src_status = format!("LỖI: {}", e);
                        self.log.push_str(&format!("{}\n", self.src_status));
                    }
                }
            }
            Msg::Locale(l) => {
                self.locale = l;
                self.recheck_unattend();
            }
            Msg::Locations(l) => {
                self.loc_busy = false;
                self.loc_sel = 0;
                self.loc = Some(l);
            }
            Msg::Prepared { ok, msg } => {
                self.job_active = false;
                self.prepared = Some(ok);
                self.progress_label = msg.clone();
                if !ok {
                    self.progress = 0.0;
                }
                self.log.push_str(&format!("{} {}\n", if ok { "XONG:" } else { "LỖI:" }, msg));
                append_tool_log(&msg);
            }
            Msg::Leftovers(l) => {
                self.cleanup_busy = false;
                self.leftovers = Some(l);
            }
            Msg::CleanDone(m) => {
                self.cleanup_msg = m;
                if self.after_setup {
                    self.clean_done_at = Some(std::time::Instant::now());
                }
                self.rm_part_confirm = false;
                self.scan_leftovers();
            }
            Msg::BlOff(m) => {
                self.log.push_str(&format!("{}\n", m));
                self.check_locations();
            }
            Msg::DownloadDone { ok, path, msg } => {
                self.dl_active = false;
                self.dl_status = msg;
                if ok {
                    self.src_path = path;
                }
            }
        }
    }
}

fn append_tool_log(m: &str) {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("nvd_toolkit_log.txt")) {
                let _ = writeln!(f, "{}", m);
            }
        }
    }
}

fn iso_catalog() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("Windows 11", "Trang tải chính thức", "https://www.microsoft.com/software-download/windows11"),
        ("Windows 10", "Trang tải chính thức", "https://www.microsoft.com/software-download/windows10"),
    ]
}

fn start_iso_download(url: String, tx: Sender<Msg>) {
    thread::spawn(move || {
        let clean = url.split(['?', '#']).next().unwrap_or("").trim().to_string();
        let mut fname: String = clean.rsplit('/').next().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_' || *c == '-').collect();
        if !fname.to_lowercase().ends_with(".iso") || fname.len() < 5 {
            fname = "windows.iso".into();
        }
        let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| PathBuf::from(".")).join("ISO");
        let _ = std::fs::create_dir_all(&dir);
        let dest = dir.join(&fname).to_string_lossy().to_string();
        let (ok, out) = run_ps(&format!("$j = Start-BitsTransfer -Source '{}' -Destination '{}' -Asynchronous -ErrorAction Stop; $j.JobId", ps_escape(&url), ps_escape(&dest)));
        let job = out.split_whitespace().find(|t| t.len() == 36 && t.matches('-').count() == 4).map(|t| t.to_string());
        let Some(job) = job.filter(|_| ok) else {
            let _ = tx.send(Msg::DownloadDone { ok: false, path: dest, msg: "Không tải được — kiểm tra lại link (link của Microsoft hết hạn sau 24 giờ).".into() });
            return;
        };
        loop {
            thread::sleep(std::time::Duration::from_secs(2));
            let (_, st) = run_ps(&format!("$j = Get-BitsTransfer -JobId '{}' -ErrorAction SilentlyContinue; if ($j) {{ \"$($j.BytesTransferred) $($j.BytesTotal) $($j.JobState)\" }} else {{ '0 0 NotFound' }}", job));
            let p: Vec<&str> = st.split_whitespace().collect();
            if p.len() < 3 {
                continue;
            }
            let (a, b): (f64, f64) = (p[0].parse().unwrap_or(0.0), p[1].parse().unwrap_or(0.0));
            if b > 0.0 {
                let _ = tx.send(Msg::Progress { pct: (a / b) as f32, label: format!("Đang tải ISO: {}% ({:.2} / {:.2} GB)", (a / b * 100.0) as u32, gb(a), gb(b)) });
            }
            match p[2] {
                "Transferred" => {
                    let _ = run_ps(&format!("Complete-BitsTransfer -JobId '{}'", job));
                    let _ = tx.send(Msg::DownloadDone { ok: true, path: dest.clone(), msg: format!("Đã tải xong: {}", dest) });
                    return;
                }
                "Error" | "TransientError" | "NotFound" => {
                    let _ = run_ps(&format!("Remove-BitsTransfer -JobId '{}' -ErrorAction SilentlyContinue", job));
                    let _ = tx.send(Msg::DownloadDone { ok: false, path: dest, msg: "Tải ISO lỗi giữa chừng — kiểm tra mạng rồi thử lại.".into() });
                    return;
                }
                "Suspended" => {
                    let _ = run_ps(&format!("Resume-BitsTransfer -JobId '{}' -ErrorAction SilentlyContinue", job));
                }
                _ => {}
            }
        }
    });
}

// ---------------- giao dien ----------------

fn apply_style(ctx: &egui::Context) {
    ctx.style_mut(|style| {
        style.visuals = egui::Visuals::light();
        style.visuals.panel_fill = PLUM;
        style.visuals.override_text_color = Some(egui::Color32::WHITE);
        style.visuals.window_fill = PLUM;
        let r = egui::CornerRadius::same(2);
        style.visuals.window_corner_radius = r;
        style.visuals.menu_corner_radius = r;
        style.visuals.widgets.noninteractive.corner_radius = r;
        style.visuals.widgets.inactive.corner_radius = r;
        style.visuals.widgets.hovered.corner_radius = r;
        style.visuals.widgets.active.corner_radius = r;
        style.visuals.widgets.open.corner_radius = r;
        style.visuals.widgets.inactive.bg_fill = egui::Color32::WHITE;
        style.visuals.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(24, 70, 45);
        style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(120, 120, 120));
        style.visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(38, 50, 56));
        style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(120, 120, 120);
        style.visuals.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(120, 120, 120);
        style.visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
        style.visuals.widgets.active.bg_fill = egui::Color32::from_rgb(90, 90, 90);
        style.visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(120, 120, 120);
        style.visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
        style.visuals.extreme_bg_color = egui::Color32::WHITE;
    });
}

fn card(ui: &mut egui::Ui, title_text: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::default()
        .fill(PLUM_DARK)
        .corner_radius(egui::CornerRadius::same(10))
        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(224, 224, 224)))
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.allocate_space(egui::vec2(ui.available_width(), 0.0));
            if !title_text.is_empty() {
                ui.label(egui::RichText::new(title_text).strong().size(13.5));
                ui.add_space(4.0);
            }
            body(ui);
        });
    ui.add_space(6.0);
}

fn black_btn(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(egui::RichText::new(text).color(egui::Color32::WHITE).strong()).fill(egui::Color32::BLACK).min_size(egui::vec2(90.0, 28.0)))
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(text).size(12.0).color(SOFT)).wrap());
}

fn opt(ui: &mut egui::Ui, v: &mut bool, title: &str, desc: &str) {
    ui.checkbox(v, egui::RichText::new(title).strong());
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        hint(ui, desc);
    });
    ui.add_space(3.0);
}

fn edit(ui: &mut egui::Ui, s: &mut String, width: f32, password: bool) -> egui::Response {
    ui.add(egui::TextEdit::singleline(s).text_color(egui::Color32::BLACK).desired_width(width).password(password))
}

impl App {
    fn ui_source(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label("File cài Windows (ISO / WIM / ESD):");
        ui.horizontal(|ui| {
            edit(ui, &mut self.src_path, ui.available_width() - 100.0, false);
            if black_btn(ui, "Browse").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Bộ cài Windows", &["iso", "wim", "esd"]).pick_file() {
                    self.src_path = p.to_string_lossy().to_string();
                }
            }
        });
        if self.src_busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(&self.src_status);
            });
        } else if self.src_status.starts_with("LỖI") {
            ui.label(egui::RichText::new(&self.src_status).color(YELLOW));
        } else {
            hint(ui, &self.src_status);
        }
        if let Some(s) = self.src.clone() {
            ui.add_space(6.0);
            ui.label("Lựa chọn phiên bản:");
            let cur = s.editions.get(self.edition_sel).cloned().unwrap_or_default();
            let before = self.edition_sel;
            egui::ComboBox::from_id_salt("edition")
                .width(ui.available_width().min(520.0))
                .selected_text(egui::RichText::new(format!("{} - {}  ({})", cur.index, cur.name, cur.arch)).color(egui::Color32::BLACK))
                .show_ui(ui, |ui| {
                    for (i, e) in s.editions.iter().enumerate() {
                        ui.selectable_value(&mut self.edition_sel, i, egui::RichText::new(format!("{} - {}  ({}, {})", e.index, e.name, e.arch, fmt_size(e.size))).color(egui::Color32::BLACK));
                    }
                });
            if before != self.edition_sel {
                self.recheck_unattend();
            }
            hint(ui, &format!("Ngôn ngữ: {}   •   Kiến trúc: {}", if cur.langs.is_empty() { "—" } else { &cur.langs }, cur.arch));
        }
        ui.add_space(10.0);
        egui::CollapsingHeader::new("Chưa có ISO? Tải từ Microsoft").show(ui, |ui| {
            for (name, note, url) in iso_catalog() {
                ui.horizontal(|ui| {
                    ui.label(format!("{} — {}", name, note));
                    if ui.button("Mở trang tải").clicked() {
                        let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
                    }
                    if ui.button("Sao chép link").clicked() {
                        ctx.copy_text(url.to_string());
                    }
                });
            }
            ui.label("Dán link ISO trực tiếp (.iso):");
            ui.horizontal(|ui| {
                edit(ui, &mut self.dl_url, ui.available_width() - 100.0, false);
                if ui.add_enabled(!self.dl_active && !self.dl_url.trim().is_empty(), egui::Button::new(egui::RichText::new("Tải về").color(egui::Color32::WHITE).strong()).fill(egui::Color32::BLACK).min_size(egui::vec2(90.0, 28.0))).clicked() {
                    let u = self.dl_url.trim().to_string();
                    if u.to_lowercase().starts_with("http") && u.to_lowercase().contains(".iso") {
                        self.dl_active = true;
                        self.dl_pct = 0.0;
                        self.dl_status = "Đang tải ISO...".into();
                        start_iso_download(u, self.tx.clone());
                    } else {
                        self.dl_status = "Link phải bắt đầu bằng http và trỏ tới file .iso.".into();
                    }
                }
            });
            if self.dl_active {
                ui.add(egui::ProgressBar::new(self.dl_pct).show_percentage());
            }
            if !self.dl_status.is_empty() {
                hint(ui, &self.dl_status);
            }
        });
    }

    fn ui_account(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Cách thiết lập").strong());
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.method_file, false, "Điền nhanh");
            hint(ui, "Tài khoản, mật khẩu và tên máy bên dưới");
        });
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.method_file, true, "File unattend.xml của tôi (nâng cao)");
            hint(ui, "File riêng — Toolkit kiểm tra và thêm phần bắt buộc");
        });
        ui.add_space(6.0);
        if !self.method_file {
            card(ui, "", |ui| {
                egui::Grid::new("quick").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Tài khoản (quản trị viên):");
                    edit(ui, &mut self.user, 240.0, false);
                    ui.end_row();
                    ui.label("Mật khẩu:");
                    ui.horizontal(|ui| {
                        edit(ui, &mut self.pass, 240.0, !self.show_pass);
                        ui.checkbox(&mut self.show_pass, "Hiện");
                    });
                    ui.end_row();
                    ui.label("Tên máy:");
                    edit(ui, &mut self.pc_name, 240.0, false);
                    ui.end_row();
                });
                hint(ui, "Để trống mật khẩu = đăng nhập không cần mật khẩu. Windows tự đăng nhập 1 lần, bỏ qua tài khoản Microsoft và màn hình mạng.");
                if let Err(e) = unattend::valid_user_name(&self.user).and_then(|_| unattend::valid_computer_name(&self.pc_name)) {
                    ui.label(egui::RichText::new(e).color(YELLOW));
                }
                hint(ui, &format!("Vùng, bàn phím, múi giờ: giống máy này ({}, {}).", self.locale.user, self.locale.tz));
            });
        } else {
            ui.horizontal(|ui| {
                edit(ui, &mut self.una_path, ui.available_width() - 100.0, false);
                if black_btn(ui, "Chọn file...").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("unattend.xml", &["xml"]).pick_file() {
                        self.una_path = p.to_string_lossy().to_string();
                        self.una_bytes = std::fs::read(&p).unwrap_or_default();
                        if self.una_bytes.is_empty() {
                            self.una_report = Some(Report { ok: false, error: "không đọc được file".into(), ..Default::default() });
                        } else {
                            self.recheck_unattend();
                        }
                    }
                }
            });
            match &self.una_report {
                None => hint(ui, "Chưa chọn file unattend.xml"),
                Some(r) if !r.ok => {
                    ui.label(egui::RichText::new(format!("File này không dùng được: {}", r.error)).color(YELLOW).strong());
                    hint(ui, "Sửa file rồi chọn lại, hoặc dùng \"Điền nhanh\".");
                }
                Some(r) => {
                    let r = r.clone();
                    card(ui, "File dùng được", |ui| {
                        ui.label(format!("Đăng nhập tự động lần đầu: tài khoản {} (quản trị viên)", r.autologon));
                        ui.label(format!("Tài khoản trong file: {}", if r.accounts.is_empty() { "—".into() } else { r.accounts.join(", ") }));
                        ui.label(format!("Vùng, múi giờ: {}", if r.region_from_file { "lấy từ file" } else { "giống máy này (file không có)" }));
                        ui.label(format!("Giữ từ file: {} thành phần, {} lệnh lúc đăng nhập đầu", r.components, r.first_logon_cmds));
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new("Toolkit thay đổi trong file:").strong());
                        for c in &r.changes {
                            hint(ui, c);
                        }
                        hint(ui, "Các tuỳ chọn tối ưu ở bước sau vẫn áp dụng (không nằm trong file).");
                    });
                }
            }
        }
    }

    fn ui_optimize(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Tối ưu trong lúc cài").strong());
        ui.add_space(4.0);
        let has_sxs = self.src.as_ref().map(|s| !s.sxs.is_empty()).unwrap_or(false);
        card(ui, "", |ui| {
            opt(ui, &mut self.block_encrypt, "Chặn tự mã hoá ổ (BitLocker)", "Windows có thể tự mã hoá ổ — mất khoá khôi phục là mất dữ liệu.");
            opt(ui, &mut self.remove_bloat, "Gỡ Copilot, Teams, Outlook mới", "Gỡ bản cài sẵn trong Windows. Teams chọn ở bước Ứng dụng vẫn được cài.");
            opt(ui, &mut self.no_onedrive, "Không dùng OneDrive", "Gỡ OneDrive và không cho tự cài lại.");
            opt(ui, &mut self.no_fast_startup, "Tắt Fast Startup", "Tránh lỗi khởi động kép, driver không nạp lại khi tắt máy.");
            ui.add_enabled_ui(has_sxs, |ui| {
                opt(ui, &mut self.netfx3, "Bật .NET Framework 3.5", if has_sxs { "Cho phần mềm cũ, kế toán, game cần .NET 2.0 - 3.5. Dùng gói trong bộ cài, không cần mạng, thêm 1-2 phút." } else { "Bộ cài này không có gói .NET 3.5 — bật sau trong Windows." });
            });
            if !has_sxs {
                self.netfx3 = false;
            }
        });
        card(ui, "Giữ lại từ máy này", |ui| {
            opt(ui, &mut self.backup_drivers, "Sao lưu và nạp lại driver", "Xuất driver của máy này, nạp vào Windows mới và WinPE (để thấy ổ NVMe / RAID).");
            opt(ui, &mut self.keep_wifi, "Giữ Wi-Fi đã lưu", "Win mới tự kết nối Wi-Fi để tải ứng dụng. File mật khẩu tạm bị xoá sau khi nạp.");
            opt(ui, &mut self.ultraviewer, "Tự cài UltraViewer", "Cài xong tự bật UltraViewer, tự chạy cùng Windows, tạo lối tắt trên màn hình nền.");
            if self.ultraviewer {
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.label("Mật khẩu cố định:");
                    ui.add(egui::TextEdit::singleline(&mut self.ultra_password).text_color(egui::Color32::BLACK).desired_width(180.0).hint_text("ít nhất 8 ký tự"));
                });
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                });
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.label("Telegram Bot Token:");
                    ui.add(egui::TextEdit::singleline(&mut self.tg_token).text_color(egui::Color32::BLACK).desired_width(180.0).hint_text("gửi ID về Telegram"));
                });
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.label("Telegram Chat ID:");
                    ui.add(egui::TextEdit::singleline(&mut self.tg_chat).text_color(egui::Color32::BLACK).desired_width(180.0).hint_text("số ID của anh"));
                });
            }
        });
    }

    fn ui_apps(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Ứng dụng tự cài khi vào Win mới (từ ninite.com)").strong());
        });
        hint(ui, "Ninite tải bản mới nhất từ trang chính thức, không kèm phần mềm rác. Cần mạng — chưa có mạng thì Toolkit thử lại ở lần đăng nhập sau.");
        ui.add_space(4.0);
        card(ui, "Ứng dụng Việt Nam (Ninite không có)", |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.evkey, "EVKey (bộ gõ tiếng Việt)");
                ui.checkbox(&mut self.unikey, "UniKey (bộ gõ tiếng Việt)");
                ui.checkbox(&mut self.zalo, "Zalo PC");
            });
            hint(ui, "Tải từ trang chính thức: EVKey (evkeyvn.com), UniKey (unikey.org), Zalo (zalo.me). Bộ gõ tự chạy cùng Windows.");
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Tìm:");
            edit(ui, &mut self.app_filter, 200.0, false);
            if ui.button("Gói cơ bản").clicked() {
                for a in ["chrome", "7zip", "vlc", "foxit", "notepadplusplus", "vcredistx15"] {
                    self.apps.insert(a.to_string());
                }
            }
            if ui.button("Bỏ chọn hết").clicked() {
                self.apps.clear();
            }
            ui.label(egui::RichText::new(format!("Đã chọn: {}", self.apps.len())).strong().color(YELLOW));
        });
        if !self.apps.is_empty() {
            let names: Vec<&str> = ninite_catalog::APPS.iter().filter(|a| self.apps.contains(a.1)).map(|a| a.2).collect();
            hint(ui, &names.join(", "));
        }
        ui.add_space(4.0);
        let filter = self.app_filter.trim().to_lowercase();
        let mut groups: Vec<&str> = Vec::new();
        for a in ninite_catalog::APPS {
            if !groups.contains(&a.0) {
                groups.push(a.0);
            }
        }
        egui::ScrollArea::vertical().id_salt("apps").max_height(ui.available_height() - 50.0).show(ui, |ui| {
            for g in groups {
                let items: Vec<_> = ninite_catalog::APPS.iter().filter(|a| a.0 == g && (filter.is_empty() || a.2.to_lowercase().contains(&filter))).collect();
                if items.is_empty() {
                    continue;
                }
                let picked = items.iter().filter(|a| self.apps.contains(a.1)).count();
                let title = if picked > 0 { format!("{}  ({} đã chọn)", g, picked) } else { g.to_string() };
                egui::CollapsingHeader::new(title).id_salt(g).default_open(!filter.is_empty()).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for a in items {
                            let mut on = self.apps.contains(a.1);
                            if ui.checkbox(&mut on, a.2).changed() {
                                if on {
                                    self.apps.insert(a.1.to_string());
                                } else {
                                    self.apps.remove(a.1);
                                }
                            }
                            ui.add_space(8.0);
                        }
                    });
                });
            }
        });
    }

    fn ui_confirm(&mut self, ui: &mut egui::Ui) {
        let ed = self.edition().unwrap_or_default();
        card(ui, "Tóm tắt", |ui| {
            ui.label(format!("Bộ cài: {}", self.src.as_ref().map(|s| s.path.clone()).unwrap_or_default()));
            ui.label(format!("Phiên bản: {} ({}), cài lên ổ C:", ed.name, ed.arch));
            if self.method_file {
                ui.label(format!("Thiết lập: file riêng {} — đăng nhập {}", self.una_path, self.una_report.as_ref().map(|r| r.autologon.clone()).unwrap_or_default()));
            } else {
                ui.label(format!("Thiết lập: tài khoản {} (quản trị viên), máy {}{}", self.user.trim(), self.pc_name.trim(), if self.pass.is_empty() { ", không mật khẩu" } else { "" }));
            }
            let mut opts = Vec::new();
            if self.block_encrypt { opts.push("chặn mã hoá ổ"); }
            if self.remove_bloat { opts.push("gỡ Copilot/Teams/Outlook"); }
            if self.no_onedrive { opts.push("bỏ OneDrive"); }
            if self.no_fast_startup { opts.push("tắt Fast Startup"); }
            if self.netfx3 { opts.push(".NET 3.5"); }
            if self.backup_drivers { opts.push("giữ driver"); }
            if self.keep_wifi { opts.push("giữ Wi-Fi"); }
            if self.ultraviewer { opts.push("UltraViewer"); }
            ui.label(format!("Tối ưu: {}", if opts.is_empty() { "không".into() } else { opts.join(", ") }));
            ui.label(format!("Ứng dụng Ninite: {}", if self.apps.is_empty() { "không".to_string() } else { format!("{} ứng dụng", self.apps.len()) }));
        });
        card(ui, "Nơi chứa file cài tạm", |ui| {
            if self.loc_busy || self.loc.is_none() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Đang kiểm tra ổ đĩa...");
                });
                return;
            }
            let l = self.loc.clone().unwrap();
            hint(ui, &format!("Cần khoảng {} cho file cài tạm.", fmt_size(l.need)));
            for (i, c) in l.choices.iter().enumerate() {
                ui.radio_value(&mut self.loc_sel, i, &c.text);
            }
            for p in &l.problems {
                ui.label(egui::RichText::new(p).color(YELLOW));
            }
            for n in &l.notes {
                hint(ui, n);
            }
            ui.horizontal(|ui| {
                if ui.button("Kiểm tra lại").clicked() {
                    self.check_locations();
                }
                if matches!(l.c_bitlocker, Some(BlState::On)) && ui.add(egui::Button::new(egui::RichText::new("Tắt BitLocker ổ C:").color(egui::Color32::WHITE).strong()).fill(RED)).clicked() {
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        let (ok, out) = bitlocker_turn_off('C');
                        let _ = tx.send(Msg::BlOff(if ok { "Đã bắt đầu giải mã C: — chờ xong rồi Kiểm tra lại (có thể mất 10-60 phút).".into() } else { format!("Không tắt được BitLocker: {}", out.trim()) }));
                    });
                }
            });
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.auto_reboot, "Chuẩn bị xong tự khởi động lại sau");
            edit(ui, &mut self.reboot_delay, 40.0, false);
            ui.label("giây");
        });
        ui.add_space(4.0);
        ui.label(egui::RichText::new("CẢNH BÁO: Ổ C: sẽ bị ĐỊNH DẠNG và cài lại Windows. Toàn bộ dữ liệu trên C: (Desktop, Documents, Downloads...) sẽ MẤT. Các ổ khác GIỮ NGUYÊN.").strong().color(YELLOW));
    }

    fn ui_cleanup(&mut self, ctx: &egui::Context) {
        let mut open = self.cleanup_open;
        let mut close = false;
        egui::Window::new(if self.after_setup { "NVD Toolkit — Hoàn tất" } else { "Dọn dẹp file cài tạm" })
            .frame(egui::Frame::default().fill(PLUM).stroke(egui::Stroke::new(2.0, egui::Color32::WHITE)).inner_margin(egui::Margin::same(12)))
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .open(&mut open)
            .show(ctx, |ui| {
                if self.after_setup {
                    ui.label(egui::RichText::new("Windows mới đã cài xong.").strong().size(15.0));
                    ui.add_space(4.0);
                }
                if self.cleanup_busy || self.leftovers.is_none() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Đang quét...");
                    });
                    return;
                }
                let l = self.leftovers.clone().unwrap();
                if let Some((c, size, used, drv)) = l.temp_part {
                    card(ui, "Phân vùng cài tạm", |ui| {
                        ui.label(format!("Phân vùng {}: \"{}\" ({}, đang chứa {}).", c, prepare::TEMP_LABEL, fmt_size(size), fmt_size(used)));
                        hint(ui, "Giữ lại để lần sau không phải thu nhỏ C: nữa, hoặc xoá để trả dung lượng lại cho C:.");
                        if drv {
                            ui.label(egui::RichText::new("Phân vùng có bản sao lưu driver (NVDSetup\\Drivers) — chép ra ổ khác trước nếu muốn giữ.").color(YELLOW));
                        }
                        ui.horizontal(|ui| {
                            if ui.button("Giữ lại cho lần sau").clicked() {
                                self.cleanup_msg = format!("Giữ phân vùng tạm {}: cho lần sau.", c);
                                if self.after_setup {
                                    close = true;
                                }
                            }
                            ui.checkbox(&mut self.rm_part_confirm, "Tôi hiểu dữ liệu trên phân vùng này sẽ mất");
                            if ui.add_enabled(self.rm_part_confirm, egui::Button::new(egui::RichText::new("Xoá và trả lại C:").color(egui::Color32::WHITE).strong()).fill(RED)).clicked() {
                                self.cleanup_busy = true;
                                let tx = self.tx.clone();
                                let le = l.clone();
                                thread::spawn(move || {
                                    let mut le2 = le.clone();
                                    le2.folders.retain(|(p, _)| !p.to_uppercase().starts_with(&format!("{}:", c)));
                                    let _ = cleanup::clean(&le2);
                                    let m = match cleanup::remove_temp_partition(c) {
                                        Ok(m) | Err(m) => m,
                                    };
                                    let _ = tx.send(Msg::CleanDone(m));
                                });
                            }
                        });
                    });
                }
                card(ui, "File cài tạm còn sót", |ui| {
                    if l.is_empty() {
                        ui.label("Không còn file cài tạm hay mục khởi động NVD nào.");
                    } else {
                        for (p, st) in &l.folders {
                            ui.label(format!("{}: {}", p, st));
                        }
                        if !l.boot_entries.is_empty() {
                            ui.label(format!("{} mục \"{}\" còn trong danh sách khởi động", l.boot_entries.len(), prepare::BOOT_DESC));
                        }
                        if !l.tags.is_empty() {
                            ui.label(format!("{} file đánh dấu ổ C:", l.tags.len()));
                        }
                        hint(ui, "Xoá file cài tạm và mục khởi động ở trên. Windows đang chạy, file ISO và dữ liệu của bạn không bị đụng tới.");
                        if ui.add(egui::Button::new(egui::RichText::new("Dọn dẹp").color(egui::Color32::WHITE).strong()).fill(GREEN).min_size(egui::vec2(100.0, 30.0))).clicked() {
                            self.cleanup_busy = true;
                            let tx = self.tx.clone();
                            let le = l.clone();
                            thread::spawn(move || {
                                let _ = run_capture("shutdown", &["/a"]);
                                let (nf, nb, errs) = cleanup::clean(&le);
                                let mut m = format!("Đã dọn {} thư mục cài tạm, {} mục khởi động.", nf, nb);
                                if !errs.is_empty() {
                                    m.push_str(&format!(" {} mục chưa dọn được: {}", errs.len(), errs.join("; ")));
                                }
                                let _ = tx.send(Msg::CleanDone(m));
                            });
                        }
                    }
                });
                if !self.cleanup_msg.is_empty() {
                    ui.label(egui::RichText::new(&self.cleanup_msg).color(YELLOW));
                }
                ui.horizontal(|ui| {
                    if ui.button("Quét lại").clicked() {
                        self.scan_leftovers();
                    }
                    if ui.button("Đóng").clicked() {
                        close = true;
                    }
                });
            });
        self.cleanup_open = open && !close;
        if self.after_setup {
            if let Some(t) = self.clean_done_at {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
                if t.elapsed().as_secs() >= 5 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if close && self.after_setup && self.step == 0 && self.src.is_none() {
            // Sau cai dat: dong luon tool
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn ui_progress_window(&mut self, ctx: &egui::Context) {
        let prog = self.progress;
        let label = self.progress_label.clone();
        let job_active = self.job_active;
        let prepared = self.prepared;
        let auto_reboot = self.auto_reboot;
        let lines: Vec<&str> = self.log.lines().collect();
        let tail = lines[lines.len().saturating_sub(60)..].join("\n");
        let mut close = false;
        let mut action: Option<&'static str> = None;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("nvd_progress_console"),
            egui::ViewportBuilder::default().with_title("Tiến trình - NVD Toolkit").with_inner_size([560.0, 400.0]).with_min_inner_size([480.0, 300.0]),
            |vctx, class| {
                apply_style(vctx);
                if vctx.input(|i| i.viewport().close_requested()) {
                    close = true;
                }
                let frame = egui::Frame::default().fill(PLUM).stroke(egui::Stroke::new(3.0, egui::Color32::WHITE)).inner_margin(egui::Margin::same(12));
                let body = |ui: &mut egui::Ui, close: &mut bool, action: &mut Option<&'static str>| {
                    ui.label(egui::RichText::new(format!("{} — {}%", label, (prog * 100.0) as u32)).strong());
                    ui.add_sized([ui.available_width(), 22.0], egui::ProgressBar::new(prog));
                    ui.add_space(4.0);
                    if job_active {
                        ui.label("Đang chuẩn bị — đừng tắt máy hay đóng tool.");
                    }
                    egui::ScrollArea::both().max_height(ui.available_height() - 50.0).stick_to_bottom(true).show(ui, |ui| {
                        ui.monospace(&tail);
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if prepared == Some(true) {
                            if ui.add(egui::Button::new(egui::RichText::new("Khởi động lại ngay").color(egui::Color32::WHITE).strong()).fill(GREEN)).clicked() {
                                *action = Some("reboot");
                            }
                            if auto_reboot && ui.button("Huỷ khởi động lại").clicked() {
                                *action = Some("abort");
                            }
                            if ui.button("Huỷ cài & dọn dẹp").clicked() {
                                *action = Some("cleanup");
                            }
                        } else if prepared == Some(false) && ui.button("Dọn dẹp file tạm").clicked() {
                            *action = Some("cleanup");
                        }
                        if !job_active && ui.button("Đóng").clicked() {
                            *close = true;
                        }
                    });
                };
                if class == egui::ViewportClass::Embedded {
                    egui::Window::new("Tiến trình").frame(frame).collapsible(false).resizable(true).default_size([560.0, 320.0]).show(vctx, |ui| body(ui, &mut close, &mut action));
                } else {
                    egui::CentralPanel::default().frame(frame).show(vctx, |ui| body(ui, &mut close, &mut action));
                }
            },
        );
        match action {
            Some("reboot") => {
                let _ = run_capture("shutdown", &["/r", "/t", "0"]);
            }
            Some("abort") => {
                let _ = run_capture("shutdown", &["/a"]);
                self.auto_reboot = false;
                self.log.push_str("Đã huỷ lệnh khởi động lại.\n");
            }
            Some("cleanup") => {
                let _ = run_capture("shutdown", &["/a"]);
                self.cleanup_open = true;
                self.scan_leftovers();
            }
            _ => {}
        }
        if close && !job_active {
            self.show_progress = false;
            if self.prepared != Some(true) {
                self.step = 4;
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        apply_style(ctx);
        while let Ok(m) = self.rx.try_recv() {
            self.handle(m);
        }
        if self.job_active || self.src_busy || self.loc_busy || self.cleanup_busy || self.dl_active {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        // Tu dong doc bo cai khi duong dan doi
        let p = self.src_path.trim().to_string();
        if !p.is_empty() && p != self.src_last && !self.src_busy && std::path::Path::new(&p).is_file() {
            self.src_last = p;
            self.check_source();
        }

        // Hop xac nhan
        if self.confirm_open {
            let mut go = false;
            let mut cancel = false;
            egui::Window::new("XÁC NHẬN — SẼ XOÁ SẠCH Ổ C:")
                .frame(egui::Frame::default().fill(PLUM).stroke(egui::Stroke::new(2.0, egui::Color32::WHITE)).inner_margin(egui::Margin::same(12)))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(egui::RichText::new("Sau khi khởi động lại, ổ C: sẽ bị ĐỊNH DẠNG và cài lại Windows.\nToàn bộ dữ liệu trên C: sẽ MẤT. Các ổ khác GIỮ NGUYÊN.\nTrước khi khởi động lại vẫn huỷ được (nút Huỷ cài & dọn dẹp).").color(YELLOW).strong());
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(egui::RichText::new("CHUẨN BỊ CÀI ĐẶT").strong().color(egui::Color32::WHITE)).fill(RED)).clicked() {
                            go = true;
                        }
                        if ui.button("Huỷ").clicked() {
                            cancel = true;
                        }
                    });
                });
            if go {
                self.confirm_open = false;
                self.start();
            }
            if cancel {
                self.confirm_open = false;
            }
        }

        egui::CentralPanel::default().frame(egui::Frame::default().fill(PLUM).inner_margin(egui::Margin::same(12))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(tex) = &self.logo {
                    ui.add(egui::Image::new(tex).fit_to_exact_size(egui::vec2(52.0, 52.0)));
                }
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("CÀI LẠI WINDOWS TỰ ĐỘNG").strong().size(16.0));
                    hint(ui, &format!("NVD Toolkit v{} — by NVD  •  không cần USB", version_short()));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if black_btn(ui, "Dọn dẹp").clicked() {
                        self.cleanup_open = true;
                        self.scan_leftovers();
                    }
                });
            });
            ui.separator();
            let titles = ["Chọn bộ cài Windows", "Tài khoản & thiết lập", "Tối ưu khi cài", "Ứng dụng tự cài", "Kiểm tra & bắt đầu", "Đang chuẩn bị"];
            let shown = self.step.min(4);
            ui.label(egui::RichText::new(format!("Step {} of 5: {}", shown + 1, titles[self.step.min(5)])).strong().size(18.0));
            if !self.is_admin {
                ui.label(egui::RichText::new("Chưa có quyền quản trị viên — chuột phải file exe > Run as administrator.").color(YELLOW));
            }
            ui.separator();
            let body_h = ui.available_height() - 64.0;
            let body_w = ui.available_width();
            egui::ScrollArea::vertical().id_salt("body").max_height(body_h).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(body_w - 18.0);
                match self.step {
                0 => self.ui_source(ui, ctx),
                1 => self.ui_account(ui),
                2 => self.ui_optimize(ui),
                3 => self.ui_apps(ui),
                4 => self.ui_confirm(ui),
                _ => {
                    ui.label(&self.progress_label);
                    ui.add(egui::ProgressBar::new(self.progress).show_percentage());
                    if !self.show_progress && ui.button("Mở cửa sổ tiến trình").clicked() {
                        self.show_progress = true;
                    }
                }
                }
            });
            ui.separator();
            let ok = self.step_ok(self.step);
            if self.step < 5 {
                if let Err(e) = &ok {
                    ui.label(egui::RichText::new(e).color(YELLOW));
                } else {
                    ui.label(" ");
                }
            }
            ui.horizontal(|ui| {
                if self.step > 0 && self.step < 5 && ui.add(egui::Button::new("Back").min_size(egui::vec2(80.0, 32.0))).clicked() {
                    self.step -= 1;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.step == 4 {
                        if ui.add_enabled(ok.is_ok() && !self.job_active, egui::Button::new(egui::RichText::new("Begin").color(egui::Color32::WHITE).strong().size(14.0)).fill(GREEN).min_size(egui::vec2(100.0, 32.0))).clicked() {
                            self.confirm_open = true;
                        }
                    } else if self.step < 4 {
                        if ui.add_enabled(ok.is_ok(), egui::Button::new(egui::RichText::new("Next").color(egui::Color32::WHITE).strong().size(14.0)).fill(GREEN).min_size(egui::vec2(100.0, 32.0))).clicked() {
                            self.step += 1;
                            if self.step == 4 {
                                self.check_locations();
                            }
                        }
                    } else if !self.job_active && ui.add(egui::Button::new("Về bước 1").min_size(egui::vec2(100.0, 32.0))).clicked() {
                        self.step = 0;
                    }
                });
            });
        });

        if self.cleanup_open {
            self.ui_cleanup(ctx);
        }
        if self.show_progress {
            self.ui_progress_window(ctx);
        }
    }
}

// ---------------- font + khoi dong ----------------

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("DejaVuSans".to_owned(), egui::FontData::from_static(include_bytes!("../assets/DejaVuSans.ttf")).into());
    fonts.font_data.insert("NotoSansMono".to_owned(), egui::FontData::from_static(include_bytes!("../assets/NotoSansMono.ttf")).into());
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "DejaVuSans".to_owned());
    fonts.families.entry(egui::FontFamily::Monospace).or_default().insert(0, "NotoSansMono".to_owned());
    fonts.families.entry(egui::FontFamily::Monospace).or_default().insert(1, "DejaVuSans".to_owned());
    ctx.set_fonts(fonts);
}

fn log_startup(msg: &str) {
    let p = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("nvd_toolkit_startup.log")))
        .unwrap_or_else(|| std::env::temp_dir().join("nvd_toolkit_startup.log"));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "[{}] {}", epoch_now(), msg);
    }
}

fn make_opts(renderer: eframe::Renderer) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([640.0, 460.0])
            .with_min_inner_size([640.0, 460.0])
            .with_max_inner_size([640.0, 460.0])
            .with_resizable(false)
            .with_title("NVD Toolkit - Cài Windows tự động")
            .with_icon(egui::IconData { rgba: include_bytes!("../assets/nvd_logo.rgba").to_vec(), width: 128, height: 128 }),
        renderer,
        ..Default::default()
    }
}

fn main() {
    log_startup(&format!("NVD Toolkit v{} khởi động", VERSION));
    std::panic::set_hook(Box::new(|info| log_startup(&format!("LỖI NGHIÊM TRỌNG: {}", info))));
    let after_setup = std::env::args().any(|a| a.eq_ignore_ascii_case("--after-setup"));
    let attempts = [("glow (OpenGL)", eframe::Renderer::Glow), ("wgpu (DirectX)", eframe::Renderer::Wgpu)];
    for (name, renderer) in attempts {
        log_startup(&format!("thử trình vẽ {}", name));
        let r = eframe::run_native(
            "NVD Toolkit",
            make_opts(renderer),
            Box::new(move |cc| {
                setup_fonts(&cc.egui_ctx);
                let mut app = App::new(after_setup);
                let img = egui::ColorImage::from_rgba_unmultiplied([128, 128], include_bytes!("../assets/nvd_logo.rgba"));
                app.logo = Some(cc.egui_ctx.load_texture("nvd_logo", img, egui::TextureOptions::default()));
                Ok(Box::new(app))
            }),
        );
        match r {
            Ok(()) => return,
            Err(e) => log_startup(&format!("trình vẽ {} lỗi: {}", name, e)),
        }
    }
}
