// Tien ich he thong: chay lenh an cua so, PowerShell, chep file lon co tien trinh,
// BitLocker, kieu firmware, quet o dia.

use std::path::Path;
use std::sync::mpsc::Sender;

use crate::Msg;

pub fn run_capture(prog: &str, args: &[&str]) -> (bool, String) {
    let prog_clean = prog.replace('\0', "");
    let args_clean: Vec<String> = args.iter().map(|a| a.replace('\0', "")).collect();
    let mut cmd = std::process::Command::new(&prog_clean);
    cmd.args(&args_clean);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    match cmd.output() {
        Ok(o) => {
            let mut s = decode_console(&o.stdout);
            let e = decode_console(&o.stderr);
            if !e.trim().is_empty() {
                s.push_str(&e);
            }
            (o.status.success(), s.replace('\0', ""))
        }
        Err(e) => (false, format!("Không chạy được {}: {}", prog_clean, e)),
    }
}

/// Mot so lenh (dism, bcdedit) in UTF-16 hoac code page OEM; doan nhanh.
fn decode_console(b: &[u8]) -> String {
    if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE {
        let u: Vec<u16> = b[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    if b.len() >= 4 && b[1] == 0 && b[3] == 0 {
        let u: Vec<u16> = b.chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    String::from_utf8_lossy(b).to_string()
}

pub fn run_ps(script: &str) -> (bool, String) {
    // Ep PowerShell xuat UTF-8 de ten Viet co dau khong bi vo.
    let full = format!("[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'; {}", script);
    run_capture(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-Command", &full],
    )
}

pub fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

pub fn gb(bytes: f64) -> f64 {
    bytes / 1_073_741_824.0
}

pub fn fmt_size(bytes: u64) -> String {
    let g = gb(bytes as f64);
    if g >= 1.0 {
        format!("{:.1} GB", g)
    } else {
        format!("{:.0} MB", bytes as f64 / 1_048_576.0)
    }
}

pub fn now_hms() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let local = (secs + 7 * 3600) % 86400;
    format!("{:02}:{:02}:{:02}", local / 3600, (local % 3600) / 60, local % 60)
}

pub fn epoch_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn is_admin() -> bool {
    run_capture("net", &["session"]).0
}

pub fn is_winpe() -> bool {
    let sysdrive = std::env::var("SystemDrive").unwrap_or_default();
    sysdrive.eq_ignore_ascii_case("X:") || Path::new(r"X:\Windows\System32\wpeutil.exe").exists()
}

/// true = UEFI, false = BIOS (Legacy). Doc tu GetFirmwareType.
pub fn is_uefi() -> bool {
    #[cfg(target_os = "windows")]
    unsafe {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetFirmwareType(ft: *mut u32) -> i32;
        }
        let mut t: u32 = 0;
        if GetFirmwareType(&mut t) != 0 {
            return t == 2;
        }
    }
    // Du phong: bcdedit cua Windows dang chay tro toi winload.efi?
    let (_, out) = run_capture("bcdedit", &["/enum", "{current}"]);
    out.to_lowercase().contains("winload.efi")
}

/// Thu muc Windows dang chay co ban cap nhat dang cho khoi dong lai khong.
pub fn pending_reboot() -> bool {
    let (_, out) = run_ps("if ((Test-Path 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsUpdate\\Auto Update\\RebootRequired') -or (Test-Path 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Component Based Servicing\\RebootPending')) { 'YES' } else { 'NO' }");
    out.contains("YES")
}

// ---------------- o dia ----------------

#[derive(Clone, Debug, Default)]
pub struct Volume {
    pub letter: char,
    pub disk: i64,
    pub part_no: i64,
    pub size: u64,
    pub free: u64,
    pub label: String,
    pub fs: String,
    pub drive_type: String, // Fixed / Removable ...
    pub bus: String,        // NVMe / SATA / USB ...
}

pub fn scan_volumes() -> Vec<Volume> {
    let script = r#"Get-Partition | Where-Object { $_.DriveLetter } | ForEach-Object {
  $v = Get-Volume -Partition $_ -ErrorAction SilentlyContinue
  $d = Get-Disk -Number $_.DiskNumber -ErrorAction SilentlyContinue
  "$($_.DriveLetter)|$($_.DiskNumber)|$($_.PartitionNumber)|$($_.Size)|$($v.SizeRemaining)|$($v.FileSystemLabel)|$($v.FileSystem)|$($v.DriveType)|$($d.BusType)"
}"#;
    let (_, out) = run_ps(script);
    let mut v = Vec::new();
    for line in out.lines() {
        let p: Vec<&str> = line.trim().split('|').collect();
        if p.len() < 9 {
            continue;
        }
        let l = p[0].trim();
        if l.len() != 1 {
            continue;
        }
        let c = l.chars().next().unwrap().to_ascii_uppercase();
        if !c.is_ascii_alphabetic() {
            continue;
        }
        v.push(Volume {
            letter: c,
            disk: p[1].trim().parse().unwrap_or(-1),
            part_no: p[2].trim().parse().unwrap_or(-1),
            size: p[3].trim().parse().unwrap_or(0),
            free: p[4].trim().parse().unwrap_or(0),
            label: p[5].trim().to_string(),
            fs: p[6].trim().to_string(),
            drive_type: p[7].trim().to_string(),
            bus: p[8].trim().to_string(),
        });
    }
    v.sort_by_key(|x| x.letter);
    v
}

// ---------------- BitLocker ----------------

#[derive(Clone, Debug, PartialEq)]
pub enum BlState {
    Off,
    On,
    Busy(u32), // dang ma hoa / giai ma, % da ma hoa
    Unknown,
}

pub fn bitlocker_state(letter: char) -> BlState {
    // Dung WMI (khong phu thuoc ngon ngu): ConversionStatus 0 = FullyDecrypted, 1 = FullyEncrypted,
    // 2/3/4/5 = dang ma hoa / giai ma.
    let script = format!(
        "$v = Get-CimInstance -Namespace 'Root\\CIMV2\\Security\\MicrosoftVolumeEncryption' -ClassName Win32_EncryptableVolume -Filter \"DriveLetter='{}:'\" -ErrorAction Stop; if (-not $v) {{ 'NONE' }} else {{ $r = Invoke-CimMethod -InputObject $v -MethodName GetConversionStatus; \"$($r.ConversionStatus)|$($r.EncryptionPercentage)\" }}",
        letter
    );
    let (ok, out) = run_ps(&script);
    let t = out.trim();
    if t.contains("NONE") {
        return BlState::Off;
    }
    if !ok {
        // May khong co BitLocker (Windows Home khong co lop WMI) => coi nhu tat.
        if t.to_lowercase().contains("invalid namespace") || t.contains("0x8004100e") {
            return BlState::Off;
        }
        return BlState::Unknown;
    }
    let p: Vec<&str> = t.lines().last().unwrap_or("").split('|').collect();
    let st: i32 = p.first().and_then(|x| x.trim().parse().ok()).unwrap_or(-1);
    let pct: u32 = p.get(1).and_then(|x| x.trim().parse().ok()).unwrap_or(0);
    match st {
        0 => BlState::Off,
        1 => BlState::On,
        2..=5 => BlState::Busy(pct),
        _ => BlState::Unknown,
    }
}

pub fn bitlocker_turn_off(letter: char) -> (bool, String) {
    run_capture("manage-bde", &["-off", &format!("{}:", letter)])
}

// ---------------- chep file lon co tien trinh ----------------

/// Chep 1 file lon bang robocopy /J, bao % theo dung luong file dich.
pub fn copy_file_progress(src: &str, dest: &str, tx: &Sender<Msg>, p0: f32, p1: f32, label: &str) -> bool {
    let src_path = Path::new(src);
    let dest_path = Path::new(dest);
    let src_dir = src_path.parent().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    let dest_dir = dest_path.parent().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    let src_name = src_path.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    let dest_name = dest_path.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    let total = std::fs::metadata(src_path).map(|m| m.len()).unwrap_or(0) as f64;
    if total == 0.0 || src_dir.is_empty() || dest_dir.is_empty() {
        return false;
    }
    let _ = std::fs::create_dir_all(&dest_dir);
    let tmp_dest = Path::new(&dest_dir).join(&src_name);
    let mut cmd = std::process::Command::new("robocopy");
    cmd.args([&src_dir, &dest_dir, &src_name, "/J", "/R:2", "/W:2", "/NP", "/NJH", "/NJS", "/NFL", "/NDL"]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => return false,
    };
    let mut last_bucket: i64 = -1;
    let ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let code = status.code().unwrap_or(99);
                let got = std::fs::metadata(&tmp_dest).map(|m| m.len()).unwrap_or(0) as f64;
                break code <= 7 && (got - total).abs() < 1.0;
            }
            Ok(None) => {
                let cur = std::fs::metadata(&tmp_dest).map(|m| m.len()).unwrap_or(0) as f64;
                let f = (cur / total).min(1.0);
                let _ = tx.send(Msg::Progress { pct: p0 + (f as f32) * (p1 - p0), label: format!("{}: {}%", label, (f * 100.0) as u32) });
                let bucket = (f * 10.0) as i64;
                if bucket != last_bucket {
                    last_bucket = bucket;
                    let _ = tx.send(Msg::Log(format!("  {}: {}% ({:.2} / {:.2} GB)", label, (f * 100.0) as u32, gb(cur), gb(total))));
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            Err(_) => break false,
        }
    };
    if ok && src_name != dest_name {
        let _ = std::fs::remove_file(dest_path);
        if std::fs::rename(&tmp_dest, dest_path).is_err() {
            return false;
        }
    }
    ok
}

/// Chep ca thu muc (robocopy /E). Khong bao %.
pub fn copy_dir(src: &str, dest: &str) -> bool {
    let (_, _) = (src, dest);
    let mut cmd = std::process::Command::new("robocopy");
    cmd.args([src, dest, "/E", "/R:2", "/W:2", "/NP", "/NJH", "/NJS", "/NFL", "/NDL"]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    match cmd.status() {
        Ok(s) => s.code().unwrap_or(99) <= 7,
        Err(_) => false,
    }
}

pub fn dir_size(p: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            if let Ok(m) = e.metadata() {
                if m.is_dir() {
                    total += dir_size(&e.path());
                } else {
                    total += m.len();
                }
            }
        }
    }
    total
}

pub fn find_guid(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'{' {
            if let Some(j) = s[i..].find('}') {
                let inner = &s[i + 1..i + j];
                if inner.len() == 36 && inner.chars().filter(|c| *c == '-').count() == 4 && inner.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
                    return Some(format!("{{{}}}", inner.to_lowercase()));
                }
            }
        }
        i += 1;
    }
    None
}
