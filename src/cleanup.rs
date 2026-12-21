// Don dep file cai tam, muc khoi dong NVD con sot, phan vung tam NVDSETUP.

use crate::prepare::{BOOT_DESC, SETUP_DIR, TEMP_LABEL};
use crate::sys::*;

#[derive(Clone, Debug, Default)]
pub struct Leftovers {
    pub folders: Vec<(String, String)>, // (duong dan, trang thai)
    pub boot_entries: Vec<String>,      // guid
    pub tags: Vec<String>,
    pub temp_part: Option<(char, u64, u64, bool)>, // (o, dung luong, da dung, co Driver-Backup)
}

impl Leftovers {
    pub fn is_empty(&self) -> bool {
        self.folders.is_empty() && self.boot_entries.is_empty() && self.tags.is_empty()
    }
}

fn folder_status(dir: &std::path::Path) -> String {
    let log = std::fs::read_to_string(dir.join("apply.log")).unwrap_or_default();
    let state = std::fs::read_to_string(dir.join("nvd-state.json")).unwrap_or_default();
    if log.contains("NVD_APPLY_DONE") {
        "đã cài xong, còn file tạm".into()
    } else if log.contains("NVD_APPLY_STOPPED") || log.contains("LOI") {
        let last = log.lines().filter(|l| l.contains("LOI")).last().unwrap_or("").trim().to_string();
        if last.is_empty() { "dừng giữa chừng lúc cài".into() } else { format!("dừng giữa chừng lúc cài — {}", last) }
    } else if !log.is_empty() {
        "dừng giữa chừng lúc cài".into()
    } else if state.contains("\"ready\"") {
        "đã chuẩn bị nhưng chưa cài".into()
    } else {
        "chuẩn bị dở dang".into()
    }
}

pub fn scan() -> Leftovers {
    let mut r = Leftovers::default();
    for v in scan_volumes() {
        let d = std::path::PathBuf::from(format!("{}:\\{}", v.letter, SETUP_DIR));
        if d.is_dir() {
            r.folders.push((d.to_string_lossy().to_string(), folder_status(&d)));
        }
        if v.label.eq_ignore_ascii_case(TEMP_LABEL) && v.letter != 'C' {
            let has_drv = d.join("Drivers").is_dir();
            r.temp_part = Some((v.letter, v.size, v.size.saturating_sub(v.free), has_drv));
        }
    }
    if let Ok(rd) = std::fs::read_dir("C:\\") {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("NVD_TARGET_") && n.ends_with(".tag") {
                r.tags.push(e.path().to_string_lossy().to_string());
            }
        }
    }
    let (_, out) = run_capture("bcdedit", &["/enum", "all", "/v"]);
    for block in out.replace("\r\n", "\n").split("\n\n") {
        if block.contains(BOOT_DESC) || block.contains("NVD Ramdisk") {
            if let Some(g) = find_guid(block) {
                if !r.boot_entries.contains(&g) {
                    r.boot_entries.push(g);
                }
            }
        }
    }
    r
}

pub fn clean(l: &Leftovers) -> (usize, usize, Vec<String>) {
    let mut errs = Vec::new();
    let mut nf = 0;
    for (p, _) in &l.folders {
        let _ = run_capture("dism", &["/Cleanup-Mountpoints"]);
        let _ = run_capture("cmd", &["/c", "attrib", "-r", "-s", "-h", &format!("{}\\*", p), "/s", "/d"]);
        let _ = run_capture("cmd", &["/c", "rmdir", "/s", "/q", p]);
        if std::path::Path::new(p).exists() {
            errs.push(format!("Không xoá hết được {}", p));
        } else {
            nf += 1;
        }
    }
    for t in &l.tags {
        let _ = std::fs::remove_file(t);
    }
    let mut nb = 0;
    for g in &l.boot_entries {
        let (ok, out) = run_capture("bcdedit", &["/delete", g, "/f"]);
        if ok { nb += 1 } else { errs.push(format!("Không xoá được mục khởi động {}: {}", g, out.trim())) }
    }
    (nf, nb, errs)
}

/// Xoa phan vung tam va gop dung luong vao C: (neu nam ngay sau C:).
pub fn remove_temp_partition(letter: char) -> Result<String, String> {
    let script = format!(
        r#"$ErrorActionPreference='Stop'
$p = Get-Partition -DriveLetter {l}
$c = Get-Partition -DriveLetter C
$adj = ($p.DiskNumber -eq $c.DiskNumber) -and ([math]::Abs($p.Offset - ($c.Offset + $c.Size)) -lt 16MB)
Remove-Partition -DiskNumber $p.DiskNumber -PartitionNumber $p.PartitionNumber -Confirm:$false
if ($adj) {{ $mx = (Get-PartitionSupportedSize -DriveLetter C).SizeMax; Resize-Partition -DriveLetter C -Size $mx; 'MERGED' }} else {{ 'FREE' }}"#,
        l = letter
    );
    let (ok, out) = run_ps(&script);
    if out.contains("MERGED") {
        Ok("Đã xoá phân vùng tạm và trả dung lượng lại cho C:.".into())
    } else if out.contains("FREE") {
        Ok("Đã xoá phân vùng tạm. Phân vùng không nằm ngay sau C: nên dung lượng để trống — gộp vào C: bằng Disk Management.".into())
    } else if ok {
        Ok("Đã xoá phân vùng tạm.".into())
    } else {
        Err(format!("Không xoá được phân vùng tạm: {}", out.trim().lines().last().unwrap_or("")))
    }
}

/// Doc exe_dir (thu muc chua exe luc chuan bi) tu nvd_config.json canh exe hien tai.
fn read_config_str(key: &str) -> String {
    let cfg = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("nvd_config.json")))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let pat = format!("\"{}\"", key);
    if let Some(pos) = cfg.find(&pat) {
        let rest = &cfg[pos + pat.len()..];
        if let Some(q1) = rest.find('"') {
            let rest = &rest[q1 + 1..];
            if let Some(q2) = rest.find('"') {
                return rest[..q2].replace("\\\\", "\\");
            }
        }
    }
    String::new()
}

pub fn read_exe_dir_from_config() -> String {
    read_config_str("exe_dir")
}

pub fn read_exe_name_from_config() -> String {
    read_config_str("exe_name")
}

fn is_fixed_drive(dir: &str) -> bool {
    // Chi xoa exe goc khi nam tren o cung trong may, khong xoa tren USB cua ky thuat vien.
    let root: Vec<u16> = format!("{}\\", &dir[..2.min(dir.len())]).encode_utf16().chain([0]).collect();
    unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) == 3 } // DRIVE_FIXED
}

/// Tu don sach sau khi vao Windows moi: thu muc NVDSetup, phan vung tam,
/// muc khoi dong con sot, file log canh exe luc chuan bi, va C:\\NVD.
pub fn auto_clean_after_setup(exe_dir: &str, exe_name: &str) -> String {
    let l = scan();
    let (nf, nb, errs) = clean(&l);
    let mut parts: Vec<String> = Vec::new();
    if nf > 0 {
        parts.push(format!("{} thư mục cài tạm", nf));
    }
    if nb > 0 {
        parts.push(format!("{} mục khởi động", nb));
    }
    if let Some((c, ..)) = l.temp_part {
        match remove_temp_partition(c) {
            Ok(_) => parts.push("phân vùng cài tạm (đã trả dung lượng cho C:)".into()),
            Err(e) => parts.push(e),
        }
    }
    // file log
    let mut log_dirs: Vec<std::path::PathBuf> = Vec::new();
    if !exe_dir.is_empty() {
        log_dirs.push(std::path::PathBuf::from(exe_dir));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            log_dirs.push(d.to_path_buf());
        }
    }
    log_dirs.push(std::env::temp_dir());
    let mut nlog = 0;
    for d in &log_dirs {
        for name in ["nvd_toolkit_startup.log", "nvd_toolkit_log.txt", "nvd_toolkit_settings.json"] {
            if std::fs::remove_file(d.join(name)).is_ok() {
                nlog += 1;
            }
        }
    }
    if nlog > 0 {
        parts.push(format!("{} file log", nlog));
    }
    // xoa exe goc chua token tren may khach (chi khi nam tren o cung trong may)
    if !exe_dir.is_empty() && exe_name.to_lowercase().ends_with(".exe") && is_fixed_drive(exe_dir) {
        if std::fs::remove_file(std::path::PathBuf::from(exe_dir).join(exe_name)).is_ok() {
            parts.push("file exe gốc".into());
        }
    }
    // tu xoa C:\NVD sau khi tool dong (exe dang chay trong do)
    let in_cnvd = std::env::current_exe()
        .map(|e| e.to_string_lossy().to_uppercase().starts_with("C:\\NVD\\"))
        .unwrap_or(false);
    if in_cnvd {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd")
            .args(["/c", "ping -n 5 127.0.0.1 >nul & rmdir /s /q C:\\NVD"])
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .spawn();
        parts.push("thư mục C:\\NVD".into());
    }
    let mut m = if parts.is_empty() {
        "Đã kiểm tra: không còn file tạm nào.".to_string()
    } else {
        format!("Đã tự dọn: {}.", parts.join(", "))
    };
    if !errs.is_empty() {
        m.push_str(&format!(" Chưa dọn được: {}", errs.join("; ")));
    }
    m
}
