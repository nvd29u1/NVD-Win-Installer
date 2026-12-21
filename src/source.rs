// Doc bo cai Windows: ISO (mount chi doc) / WIM / ESD.
// Dung Get-WindowsImage (ten thuoc tinh khong bi dich theo ngon ngu Windows).

use crate::sys::{ps_escape, run_ps};

#[derive(Clone, Debug, Default)]
pub struct Edition {
    pub index: u32,
    pub name: String,
    pub arch: String, // amd64 / arm64 / x86
    pub size: u64,
    pub langs: String,
}

#[derive(Clone, Debug, Default)]
pub struct SourceInfo {
    pub path: String,       // duong dan nguoi dung chon
    pub is_iso: bool,
    pub image_path: String, // install.wim/esd (trong ISO da mount, hoac chinh file)
    pub image_kind: String, // WIM / ESD
    pub image_size: u64,
    pub boot_wim: String,   // sources\boot.wim trong ISO (rong neu khong co)
    pub boot_sdi: String,   // boot\boot.sdi trong ISO (rong neu khong co)
    pub sxs: String,        // sources\sxs trong ISO (rong neu khong co)
    pub sxs_size: u64,
    pub editions: Vec<Edition>,
}

pub fn arch_name(code: i64) -> &'static str {
    match code {
        0 => "x86",
        5 => "arm",
        9 => "amd64",
        12 => "arm64",
        _ => "amd64",
    }
}

/// Mount ISO (chi doc) va tra ve ky tu o. Neu da mount san thi dung lai.
pub fn mount_iso(iso: &str) -> Result<char, String> {
    let s = format!(
        "$i = Get-DiskImage -ImagePath '{p}' -ErrorAction Stop; if (-not $i.Attached) {{ Mount-DiskImage -ImagePath '{p}' -Access ReadOnly -StorageType ISO -ErrorAction Stop | Out-Null; Start-Sleep -Milliseconds 800 }}; (Get-DiskImage -ImagePath '{p}' | Get-Volume).DriveLetter",
        p = ps_escape(iso)
    );
    let (ok, out) = run_ps(&s);
    let letter = out
        .lines()
        .map(|l| l.trim())
        .find(|l| l.len() == 1 && l.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false))
        .and_then(|l| l.chars().next());
    match letter {
        Some(c) => Ok(c.to_ascii_uppercase()),
        None => Err(if ok { "Mount được ISO nhưng không lấy được ký tự ổ.".into() } else { format!("Không mount được ISO: {}", out.trim()) }),
    }
}

pub fn dismount_iso(iso: &str) {
    let _ = run_ps(&format!("Dismount-DiskImage -ImagePath '{}' -ErrorAction SilentlyContinue | Out-Null", ps_escape(iso)));
}

pub fn read_editions(image: &str) -> Result<Vec<Edition>, String> {
    let s = format!(
        "Get-WindowsImage -ImagePath '{p}' -ErrorAction Stop | ForEach-Object {{ $d = Get-WindowsImage -ImagePath '{p}' -Index $_.ImageIndex -ErrorAction SilentlyContinue; \"$($_.ImageIndex)|$($_.ImageName)|$($d.Architecture)|$($_.ImageSize)|$($d.Languages -join ',')\" }}",
        p = ps_escape(image)
    );
    let (ok, out) = run_ps(&s);
    let mut v = Vec::new();
    for line in out.lines() {
        let p: Vec<&str> = line.trim().split('|').collect();
        if p.len() < 5 {
            continue;
        }
        let Ok(idx) = p[0].trim().parse::<u32>() else { continue };
        v.push(Edition {
            index: idx,
            name: p[1].trim().to_string(),
            arch: arch_name(p[2].trim().parse().unwrap_or(9)).to_string(),
            size: p[3].trim().parse().unwrap_or(0),
            langs: p[4].trim().to_string(),
        });
    }
    if v.is_empty() {
        return Err(if ok { "Không đọc được danh sách phiên bản trong file.".into() } else { format!("Lỗi đọc file cài: {}", out.trim().lines().last().unwrap_or("")) });
    }
    Ok(v)
}

/// So index cua boot.wim (2 = Windows Setup, 1 = WinPE).
pub fn boot_wim_index(boot_wim: &str) -> u32 {
    let (_, out) = run_ps(&format!("(Get-WindowsImage -ImagePath '{}' -ErrorAction SilentlyContinue | Measure-Object).Count", ps_escape(boot_wim)));
    let n: u32 = out.trim().lines().last().unwrap_or("1").trim().parse().unwrap_or(1);
    if n >= 2 { 2 } else { 1 }
}

pub fn inspect(path: &str) -> Result<SourceInfo, String> {
    let low = path.to_lowercase();
    let mut info = SourceInfo { path: path.to_string(), ..Default::default() };
    if low.ends_with(".iso") {
        info.is_iso = true;
        let d = mount_iso(path)?;
        let root = format!("{}:\\", d);
        let wim = format!("{}sources\\install.wim", root);
        let esd = format!("{}sources\\install.esd", root);
        let swm = format!("{}sources\\install.swm", root);
        if std::path::Path::new(&wim).exists() {
            info.image_path = wim;
            info.image_kind = "WIM".into();
        } else if std::path::Path::new(&esd).exists() {
            info.image_path = esd;
            info.image_kind = "ESD".into();
        } else if std::path::Path::new(&swm).exists() {
            return Err("ISO dùng install.swm (chia nhỏ) — chưa hỗ trợ. Hãy dùng ISO gốc của Microsoft.".into());
        } else {
            return Err("Không tìm thấy sources\\install.wim / install.esd trong ISO.".into());
        }
        let bw = format!("{}sources\\boot.wim", root);
        if std::path::Path::new(&bw).exists() {
            info.boot_wim = bw;
        }
        let sdi = format!("{}boot\\boot.sdi", root);
        if std::path::Path::new(&sdi).exists() {
            info.boot_sdi = sdi;
        }
        let sxs = format!("{}sources\\sxs", root);
        if std::path::Path::new(&sxs).is_dir() {
            info.sxs_size = crate::sys::dir_size(std::path::Path::new(&sxs));
            if info.sxs_size > 0 {
                info.sxs = sxs;
            }
        }
    } else if low.ends_with(".wim") || low.ends_with(".esd") {
        info.image_path = path.to_string();
        info.image_kind = if low.ends_with(".esd") { "ESD".into() } else { "WIM".into() };
        // Thu tim boot.wim / sxs canh file (vi du thu muc sources da giai nen tu ISO).
        if let Some(dir) = std::path::Path::new(path).parent() {
            let bw = dir.join("boot.wim");
            if bw.exists() {
                info.boot_wim = bw.to_string_lossy().to_string();
            }
            let sxs = dir.join("sxs");
            if sxs.is_dir() {
                info.sxs_size = crate::sys::dir_size(&sxs);
                if info.sxs_size > 0 {
                    info.sxs = sxs.to_string_lossy().to_string();
                }
            }
            if let Some(root) = dir.parent() {
                let sdi = root.join("boot").join("boot.sdi");
                if sdi.exists() {
                    info.boot_sdi = sdi.to_string_lossy().to_string();
                }
            }
        }
    } else {
        return Err("Chỉ nhận file .iso, .wim hoặc .esd.".into());
    }
    info.image_size = std::fs::metadata(&info.image_path).map(|m| m.len()).unwrap_or(0);
    info.editions = read_editions(&info.image_path)?;
    Ok(info)
}
