// Chuan bi cai Windows ngay tu Windows dang chay (khong can USB):
//  1. Chon noi chua file cai tam: o khac du cho / phan vung NVDSETUP giu lai / thu nho C:
//  2. Sao luu driver, Wi-Fi; chep install.wim/esd, boot.wim, boot.sdi, sxs (.NET 3.5)
//  3. Nap lenh NVD vao boot.wim (winpeshl.ini) + driver o cung (de WinPE thay o)
//  4. Tao muc khoi dong RAM disk "NVD Cai Windows" (bootsequence 1 lan)
//  5. Khoi dong lai -> WinPE: dinh dang C:, Apply-Image, unattend, driver, .NET 3.5,
//     toi uu offline, bcdboot, xoa muc khoi dong tam -> vao Win moi.
// Loi truoc buoc dinh dang => quay lai Windows cu, khong mat gi.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use crate::source::{Edition, SourceInfo};
use crate::sys::*;
use crate::Msg;

pub const BOOT_DESC: &str = "NVD Cai Windows";
pub const SETUP_DIR: &str = "NVDSetup";
pub const TEMP_LABEL: &str = "NVDSETUP";

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub source: SourceInfo,
    pub edition: Edition,
    pub unattend_xml: String,
    pub block_encrypt: bool,
    pub remove_bloat: bool,
    pub no_onedrive: bool,
    pub no_fast_startup: bool,
    pub netfx3: bool,
    pub backup_drivers: bool,
    pub keep_wifi: bool,
    pub ultraviewer: bool,
    pub ultra_password: String,
    pub tg_token: String,
    pub tg_chat: String,
    pub evkey: bool,
    pub unikey: bool,
    pub zalo: bool,
    pub ninite: Vec<String>,
    pub location: Location,
    pub auto_reboot: bool,
    pub reboot_delay: u32,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Location {
    #[default]
    None,
    /// Thu muc NVDSetup tren 1 o khac (giu nguyen du lieu o do).
    Volume(char),
    /// Phan vung tam NVDSETUP da giu lai tu lan truoc.
    Kept(char),
    /// Thu nho C: (byte) de tao phan vung tam NVDSETUP.
    ShrinkC(u64),
}

#[derive(Clone, Debug)]
pub struct LocationChoice {
    pub loc: Location,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct LocationCheck {
    pub need: u64,
    pub choices: Vec<LocationChoice>,
    pub problems: Vec<String>,
    pub notes: Vec<String>,
    pub c_bitlocker: Option<BlState>,
}

/// Dung luong can cho thu muc cai tam.
pub fn space_needed(o: &Options) -> u64 {
    let mut n = o.source.image_size;
    n += 800 * 1024 * 1024; // boot.wim + boot.sdi
    if o.netfx3 {
        n += o.source.sxs_size;
    }
    if o.backup_drivers {
        n += 2 * 1024 * 1024 * 1024;
    }
    n += 1024 * 1024 * 1024; // du phong
    n
}

pub fn check_locations(o: &Options) -> LocationCheck {
    let need = space_needed(o);
    let mut r = LocationCheck { need, ..Default::default() };
    let vols = scan_volumes();
    let c = vols.iter().find(|v| v.letter == 'C').cloned();
    let iso_on_c = o.source.path.to_uppercase().starts_with("C:");
    // 1) Phan vung tam giu lai
    for v in &vols {
        if v.letter == 'C' || !v.label.eq_ignore_ascii_case(TEMP_LABEL) {
            continue;
        }
        if v.free >= need {
            r.choices.push(LocationChoice { loc: Location::Kept(v.letter), text: format!("Dùng lại phân vùng tạm {}: ({} trống) — ổ C: không cần thu nhỏ lại", v.letter, fmt_size(v.free)) });
        } else {
            r.notes.push(format!("Phân vùng tạm {}: chỉ còn {} trống, cần {}.", v.letter, fmt_size(v.free), fmt_size(need)));
        }
    }
    // 2) O khac co du cho (o trong may, NTFS, khong ma hoa)
    for v in &vols {
        if v.letter == 'C' || v.label.eq_ignore_ascii_case(TEMP_LABEL) {
            continue;
        }
        if !v.drive_type.eq_ignore_ascii_case("Fixed") || v.bus.eq_ignore_ascii_case("USB") {
            continue;
        }
        if !v.fs.eq_ignore_ascii_case("NTFS") {
            continue;
        }
        if v.free < need {
            continue;
        }
        match bitlocker_state(v.letter) {
            BlState::Off => {}
            _ => {
                r.notes.push(format!("Ổ {}: đang bật BitLocker nên không dùng để chứa file cài tạm.", v.letter));
                continue;
            }
        }
        r.choices.push(LocationChoice { loc: Location::Volume(v.letter), text: format!("Chép file cài tạm vào {}:\\{} ({} trống) — dữ liệu ổ {}: giữ nguyên", v.letter, SETUP_DIR, fmt_size(v.free), v.letter) });
    }
    // 3) Thu nho C:
    let bl = bitlocker_state('C');
    r.c_bitlocker = Some(bl.clone());
    match &bl {
        BlState::On => r.problems.push("Ổ C: đang bật BitLocker — WinPE không đọc được ổ C: và C: không thu nhỏ được. Bấm \"Tắt BitLocker ổ C:\" rồi chờ giải mã xong.".into()),
        BlState::Busy(p) => r.problems.push(format!("BitLocker trên C: đang mã hoá / giải mã ({}%) — chờ xong rồi Kiểm tra lại.", p)),
        BlState::Unknown => r.notes.push("Không đọc được trạng thái BitLocker của C: — nếu C: đang mã hoá, hãy tắt BitLocker trước.".into()),
        BlState::Off => {}
    }
    if r.choices.is_empty() {
        if let Some(c) = &c {
            let shrink = ((need + 512 * 1024 * 1024) / (1024 * 1024 * 1024) + 1) * 1024 * 1024 * 1024;
            if bl == BlState::Off {
                let (_, out) = run_ps("$s = Get-PartitionSupportedSize -DriveLetter C -ErrorAction Stop; \"$($s.SizeMin)|$($s.SizeMax)\"");
                let p: Vec<u64> = out.trim().lines().last().unwrap_or("").split('|').filter_map(|x| x.trim().parse().ok()).collect();
                if p.len() == 2 {
                    let can = c.size.saturating_sub(p[0]);
                    let after = c.size.saturating_sub(shrink);
                    if c.free < shrink + 3 * 1024 * 1024 * 1024 {
                        r.problems.push(format!("Ổ C: còn {} trống, cần ít nhất {} (3 GB trong đó cho Windows đang chạy) — dọn bớt C:{} rồi Kiểm tra lại.", fmt_size(c.free), fmt_size(shrink + 3 * 1024 * 1024 * 1024), if iso_on_c { ", chuyển ISO sang USB" } else { "" }));
                    } else if can < shrink {
                        r.problems.push(format!("Ổ C: chỉ thu nhỏ được {}, cần {} — dọn bớt C: hoặc tắt ngủ đông (powercfg /h off) rồi Kiểm tra lại.", fmt_size(can), fmt_size(shrink)));
                    } else if after < 40 * 1024 * 1024 * 1024 {
                        r.problems.push(format!("Sau khi thu nhỏ C: chỉ còn {}, cần ít nhất 40 GB cho Windows mới — hãy thêm 1 ổ khác để chứa file cài.", fmt_size(after)));
                    } else {
                        r.choices.push(LocationChoice { loc: Location::ShrinkC(shrink), text: format!("Không ổ nào đủ chỗ — thu nhỏ C: khoảng {} để tạo phân vùng tạm {} ngay sau C: (huỷ trước khi khởi động lại thì trả lại cho C:)", fmt_size(shrink), TEMP_LABEL) });
                    }
                } else {
                    r.problems.push("Không đọc được ổ C: có thể thu nhỏ bao nhiêu (máy phản hồi chậm) — bấm Kiểm tra lại.".into());
                }
            }
        } else {
            r.problems.push("Không đọc được thông tin ổ C:.".into());
        }
    }
    if iso_on_c && o.source.is_iso {
        r.notes.push(format!("File ISO {} nằm trên ổ C: và sẽ bị xoá cùng C: — chép sang USB/ổ khác nếu muốn giữ.", o.source.path));
    }
    if pending_reboot() {
        r.notes.push("Windows đang có bản cập nhật chờ khởi động lại — không ảnh hưởng vì C: sẽ được cài mới, chỉ khởi động vào trình cài lâu hơn vài phút.".into());
    }
    r
}

// ---------------- noi dung script ----------------

fn letters_scan() -> &'static str {
    "C D E F G H I J K L M N O P Q R S T U V W Y Z"
}

pub fn winpeshl_ini() -> String {
    "[LaunchApps]\r\n%SYSTEMROOT%\\System32\\wpeinit.exe\r\n%SYSTEMROOT%\\System32\\cmd.exe, /c %SYSTEMROOT%\\System32\\nvd-launch.cmd\r\n".to_string()
}

pub fn launch_cmd(sid: &str) -> String {
    format!(
        "@echo off\r\ncolor 0A\r\ntitle NVD Toolkit\r\nreg add HKCU\\Console /v QuickEdit /t REG_DWORD /d 0 /f >nul 2>&1\r\necho Dang tim thu muc cai dat NVD...\r\nfor %%d in ({l}) do if exist \"%%d:\\{dir}\\nvd-{sid}.id\" (\r\n  start /wait \"NVD Toolkit\" cmd /c \"\"%%d:\\{dir}\\nvd-apply.cmd\" %%d:\"\r\n  exit /b\r\n)\r\necho.\r\necho KHONG TIM THAY thu muc {dir} (co the WinPE thieu driver o cung).\r\necho Go: wpeutil reboot  de quay lai Windows cu (khong mat du lieu).\r\ncmd /k\r\n",
        l = letters_scan(),
        dir = SETUP_DIR,
        sid = sid
    )
}

pub struct ApplyParams<'a> {
    pub sid: &'a str,
    pub image_file: &'a str, // install.wim / install.esd
    pub index: u32,
    pub drivers: bool,
    pub netfx: bool,
    pub block_encrypt: bool,
    pub no_fast_startup: bool,
    pub no_onedrive: bool,
    pub loader_guid: &'a str,
    pub ramdisk_guid: &'a str,
    pub old_guid: &'a str,
}

pub fn apply_cmd(p: &ApplyParams) -> String {
    let mut s = String::new();
    let mut w = |line: &str| {
        s.push_str(line);
        s.push_str("\r\n");
    };
    w("@echo off");
    w("setlocal EnableExtensions");
    w("color 0A");
    w("title NVD Toolkit - Dang cai Windows (by NVD)");
    w("set \"S=%~1\"");
    w(&format!("set \"R=%S%\\{}\"", SETUP_DIR));
    w("set \"LOG=%R%\\apply.log\"");
    w(">\"%R%\\status.txt\" echo 0^|run^|Dang chuan bi...");
    w("if exist \"%R%\\nvd_pe_gui.exe\" start \"\" \"%R%\\nvd_pe_gui.exe\" \"%R%\"");
    w("echo ===== NVD Toolkit - WinPE %date% %time% ===== >> \"%LOG%\"");
    w("cls");
    w("echo.");
    w("echo   ==================================================");
    w("echo      NVD TOOLKIT - CAI WINDOWS TU DONG   (by NVD)");
    w("echo   ==================================================");
    w("echo.");
    w("set \"T=\"");
    w("set \"TRY=0\"");
    w(&format!("for %%d in ({}) do if exist \"%%d:\\NVD_TARGET_{}.tag\" set \"T=%%d:\"", letters_scan(), p.sid));
    // Sap nguon dung luc dang format: file danh dau tren o dich bi xoa cung format,
    // nen tim lai o dich bang ma dinh danh phan vung da ghi truoc khi format.
    w("if defined T goto :have_target");
    w("if not exist \"%R%\\target_guid.txt\" goto :notarget");
    w("if not exist \"%R%\\formatting.txt\" goto :notarget");
    w("set /p TGUID=<\"%R%\\target_guid.txt\"");
    w(&format!("for %%d in ({}) do for /f \"tokens=*\" %%g in ('mountvol %%d: /L 2^>nul') do if /i \"%%g\"==\"%TGUID%\" if /i not \"%%d:\"==\"%S%\" set \"T=%%d:\"", letters_scan()));
    w("if not defined T goto :notarget");
    w("echo Tim lai o dich %T% bang ma phan vung sau khi mat danh dau >> \"%LOG%\"");
    w("goto :have_target");
    w(":notarget");
    w("echo LOI: khong tim thay o C: cu.");
    w("echo LOI: khong tim thay o dich >> \"%LOG%\"");
    w("goto :failsafe");
    w(":have_target");
    w(&format!("if not exist \"%R%\\{}\" (", p.image_file));
    w("  echo LOI: thieu file cai Windows. O dich CHUA bi dong toi.");
    w("  echo LOI: thieu file cai >> \"%LOG%\"");
    w("  goto :failsafe");
    w(")");
    w("echo O dich: %T%   Thu muc cai: %R%");
    w("echo O dich: %T% >> \"%LOG%\"");
    w("echo.");
    // Sap nguon giua chung: hen san lan khoi dong sau lai vao WinPE de cai tiep tu dau.
    // Dem so lan thu, qua 3 lan thi dung o failsafe tranh vong lap vo han.
    w("set \"TRY=0\"");
    w("if exist \"%R%\\retry.txt\" set /p TRY=<\"%R%\\retry.txt\"");
    w("set /a TRY+=1");
    w(">\"%R%\\retry.txt\" echo %TRY%");
    w("echo Lan thu cai: %TRY% >> \"%LOG%\"");
    w("if %TRY% GTR 3 goto :failsafe");
    w(&format!("bcdedit /bootsequence {} >> \"%LOG%\" 2>&1", p.loader_guid));
    w("if not exist \"%R%\\target_guid.txt\" for /f \"tokens=*\" %%g in ('mountvol %T% /L 2^>nul') do >\"%R%\\target_guid.txt\" echo %%g");
    w("echo formatting> \"%R%\\formatting.txt\"");
    w(">\"%R%\\status.txt\" echo 1^|run^|Dinh dang o dich (NTFS)...");
    w("echo [1/6] Dinh dang o %T% (NTFS)...");
    w("(echo select volume %T:~0,1%& echo format fs=ntfs quick label=Windows override& echo exit) > \"%TEMP%\\nvd_fmt.txt\"");
    w("diskpart /s \"%TEMP%\\nvd_fmt.txt\" >> \"%LOG%\" 2>&1");
    w("if errorlevel 1 (");
    w("  echo LOI: khong dinh dang duoc %T% >> \"%LOG%\"");
    w("  echo LOI: khong dinh dang duoc %T%.");
    w("  goto :failsafe");
    w(")");
    w(&format!("echo NVD> \"%T%\\NVD_TARGET_{}.tag\"", p.sid));
    w("echo formatted> \"%R%\\formatted.txt\"");
    w(":apply");
    w(">\"%R%\\status.txt\" echo 2^|run^|Giai nen Windows...");
    w(&format!("echo [2/6] Giai nen Windows (phien ban {})... mat khoang 5-15 phut", p.index));
    w(&format!("dism /Apply-Image /ImageFile:\"%R%\\{}\" /Index:{} /ApplyDir:%T%\\ /LogPath:\"%R%\\dism_apply.log\" > \"%R%\\dism_out.txt\" 2>&1", p.image_file, p.index));
    w("if errorlevel 1 goto :applyfail");
    w("goto :applied");
    w(":applyfail");
    w(">\"%R%\\status.txt\" echo 2^|error^|Giai nen Windows loi");
    w("echo LOI giai nen Windows >> \"%LOG%\"");
    w("echo.");
    w("echo LOI giai nen Windows. Go R roi Enter de thu lai, hoac C de mo cmd.");
    w("set \"ANS=R\"");
    w("set /p ANS=Lua chon: ");
    w("if /i \"%ANS%\"==\"C\" cmd /k");
    w("goto :apply");
    w(":applied");
    w("echo Giai nen xong >> \"%LOG%\"");
    w(">\"%R%\\status.txt\" echo 3^|run^|Chep unattend.xml...");
    w("echo [3/6] Chep unattend.xml...");
    w("mkdir \"%T%\\Windows\\Panther\" 2>nul");
    w("copy /Y \"%R%\\unattend.xml\" \"%T%\\Windows\\Panther\\unattend.xml\" >> \"%LOG%\" 2>&1");
    w(">\"%R%\\status.txt\" echo 4^|run^|Driver va thanh phan...");
    w("echo [4/6] Driver va thanh phan...");
    if p.drivers {
        w("if exist \"%R%\\Drivers\" dism /Image:%T%\\ /Add-Driver /Driver:\"%R%\\Drivers\" /Recurse >> \"%LOG%\" 2>&1");
        w("echo Nap driver xong >> \"%LOG%\"");
    }
    if p.netfx {
        w("if exist \"%R%\\sxs\" dism /Image:%T%\\ /Enable-Feature /FeatureName:NetFx3 /All /Source:\"%R%\\sxs\" /LimitAccess >> \"%LOG%\" 2>&1");
        w("echo Bat .NET 3.5 xong >> \"%LOG%\"");
    }
    w(">\"%R%\\status.txt\" echo 5^|run^|Toi uu truoc khi vao Windows...");
    w("echo [5/6] Toi uu truoc khi vao Windows...");
    w("reg load HKLM\\NVD_SYS \"%T%\\Windows\\System32\\config\\SYSTEM\" >> \"%LOG%\" 2>&1");
    if p.block_encrypt {
        w("reg add \"HKLM\\NVD_SYS\\ControlSet001\\Control\\BitLocker\" /v PreventDeviceEncryption /t REG_DWORD /d 1 /f >> \"%LOG%\" 2>&1");
    }
    if p.no_fast_startup {
        w("reg add \"HKLM\\NVD_SYS\\ControlSet001\\Control\\Session Manager\\Power\" /v HiberbootEnabled /t REG_DWORD /d 0 /f >> \"%LOG%\" 2>&1");
    }
    w("reg unload HKLM\\NVD_SYS >> \"%LOG%\" 2>&1");
    w("reg load HKLM\\NVD_SOFT \"%T%\\Windows\\System32\\config\\SOFTWARE\" >> \"%LOG%\" 2>&1");
    w("reg add \"HKLM\\NVD_SOFT\\Microsoft\\Windows\\CurrentVersion\\OOBE\" /v BypassNRO /t REG_DWORD /d 1 /f >> \"%LOG%\" 2>&1");
    if p.no_onedrive {
        w("reg add \"HKLM\\NVD_SOFT\\Policies\\Microsoft\\Windows\\OneDrive\" /v DisableFileSyncNGSC /t REG_DWORD /d 1 /f >> \"%LOG%\" 2>&1");
    }
    w("reg unload HKLM\\NVD_SOFT >> \"%LOG%\" 2>&1");
    if p.no_onedrive {
        w("reg load HKU\\NVD_DEF \"%T%\\Users\\Default\\NTUSER.DAT\" >> \"%LOG%\" 2>&1");
        w("reg delete \"HKU\\NVD_DEF\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\" /v OneDriveSetup /f >> \"%LOG%\" 2>&1");
        w("reg unload HKU\\NVD_DEF >> \"%LOG%\" 2>&1");
    }
    w("mkdir \"%T%\\NVD\" 2>nul");
    w("xcopy \"%R%\\post\\*\" \"%T%\\NVD\\\" /E /I /Y /H >> \"%LOG%\" 2>&1");
    w(">\"%R%\\status.txt\" echo 6^|run^|Tao khoi dong cho Windows moi...");
    w("echo [6/6] Tao khoi dong cho Windows moi...");
    w("bcdboot %T%\\Windows >> \"%LOG%\" 2>&1");
    w("if errorlevel 1 bcdboot %T%\\Windows /f ALL >> \"%LOG%\" 2>&1");
    w(&format!("bcdedit /delete {} /f >> \"%LOG%\" 2>&1", p.loader_guid));
    w(&format!("bcdedit /delete {} /f >> \"%LOG%\" 2>&1", p.ramdisk_guid));
    if !p.old_guid.is_empty() {
        w(&format!("bcdedit /delete {} /f >> \"%LOG%\" 2>&1", p.old_guid));
    }
    w("echo NVD_APPLY_DONE >> \"%LOG%\"");
    w("copy /Y \"%LOG%\" \"%T%\\NVD\\apply.log\" >nul 2>&1");
    w("echo.");
    w(">\"%R%\\status.txt\" echo 7^|done^|Hoan tat");
    w("echo HOAN TAT. Khoi dong lai vao Windows moi...");
    w("echo Neu may khong tu khoi dong lai sau 1 phut: giu nut nguon tat may, bat lai la vao Windows moi.");
    w("wpeutil reboot");
    w("ping -n 4 127.0.0.1 >nul");
    w("wpeutil reboot");
    w("exit /b");
    w(":failsafe");
    w("if exist \"%R%\\formatted.txt\" goto :failsafe_formatted");
    w("if exist \"%R%\\formatting.txt\" goto :failsafe_formatted");
    w(&format!("bcdedit /delete {} /f >> \"%LOG%\" 2>&1", p.loader_guid));
    w(&format!("bcdedit /delete {} /f >> \"%LOG%\" 2>&1", p.ramdisk_guid));
    w(">\"%R%\\status.txt\" echo 0^|stopped^|Da dung");
    w("echo NVD_APPLY_STOPPED >> \"%LOG%\"");
    w("echo.");
    w("echo May se quay lai Windows cu sau 30 giay. Mo NVD Toolkit de don dep file tam.");
    w("ping -n 31 127.0.0.1 >nul");
    w("wpeutil reboot");
    w("exit /b");
    w(":failsafe_formatted");
    w("if %TRY% GTR 3 goto :failsafe_giveup");
    w(">\"%R%\\status.txt\" echo 0^|error^|Cai loi, se thu lai");
    w("echo NVD_APPLY_RETRY >> \"%LOG%\"");
    w("echo.");
    w("echo Cai loi nhung o dich da format. May se khoi dong lai va tu cai tiep sau 30 giay.");
    w("echo Neu loi lap lai qua 3 lan, may se dung tai day de kiem tra.");
    w("ping -n 31 127.0.0.1 >nul");
    w("wpeutil reboot");
    w("exit /b");
    w(":failsafe_giveup");
    w(">\"%R%\\status.txt\" echo 0^|error^|Cai loi qua 3 lan");
    w("echo NVD_APPLY_GIVEUP >> \"%LOG%\"");
    w("echo.");
    w("echo Cai loi qua 3 lan. May dung tai day, kiem tra file cai va o cung roi cai lai.");
    w(&format!("bcdedit /delete {} /f >> \"%LOG%\" 2>&1", p.loader_guid));
    w(&format!("bcdedit /delete {} /f >> \"%LOG%\" 2>&1", p.ramdisk_guid));
    w("echo Da go hen khoi dong WinPE de may khong lap lai vo han.");
    w("cmd /k");
    w("exit /b");
    w("wpeutil reboot");
    s
}

pub fn postinstall_config(o: &Options, setup_root: &str, temp_partition: bool, exe_dir: &str, exe_name: &str) -> String {
    let apps: Vec<String> = o.ninite.iter().map(|a| format!("\"{}\"", a.replace('"', ""))).collect();
    format!(
        "{{\n  \"remove_bloat\": {},\n  \"no_onedrive\": {},\n  \"no_fast_startup\": {},\n  \"block_encrypt\": {},\n  \"ultraviewer\": {},\n  \"ultra_password\": \"{}\",\n  \"tg_token\": \"{}\",\n  \"tg_chat\": \"{}\",\n  \"wifi\": {},\n  \"evkey\": {},\n  \"unikey\": {},\n  \"zalo\": {},\n  \"ninite\": [{}],\n  \"setup_root\": \"{}\",\n  \"temp_partition\": {},\n  \"exe_dir\": \"{}\",\n  \"exe_name\": \"{}\"\n}}\n",
        o.remove_bloat,
        o.no_onedrive,
        o.no_fast_startup,
        o.block_encrypt,
        o.ultraviewer,
        o.ultra_password.replace('\\', "\\\\").replace('"', ""),
        o.tg_token.replace('\\', "\\\\").replace('"', ""),
        o.tg_chat.replace('\\', "\\\\").replace('"', ""),
        o.keep_wifi,
        o.evkey, o.unikey, o.zalo,
        apps.join(", "),
        setup_root.replace('\\', "\\\\"),
        temp_partition,
        exe_dir.replace('\\', "\\\\"),
        exe_name.replace('\\', "\\\\").replace('"', "")
    )
}

// ---------------- driver o cung cho WinPE ----------------

fn inf_class(p: &Path) -> String {
    let Ok(b) = std::fs::read(p) else { return String::new() };
    let text = if b.len() > 2 && ((b[0] == 0xFF && b[1] == 0xFE) || (b.len() > 3 && b[1] == 0 && b[3] == 0)) {
        let start = if b[0] == 0xFF { 2 } else { 0 };
        let u: Vec<u16> = b[start..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else {
        String::from_utf8_lossy(&b).to_string()
    };
    for line in text.lines() {
        let t = line.trim();
        let low = t.to_lowercase();
        if low.starts_with("class") && !low.starts_with("classguid") {
            if let Some(v) = t.split('=').nth(1) {
                return v.split(';').next().unwrap_or("").trim().trim_matches('"').to_string();
            }
        }
    }
    String::new()
}

fn storage_driver_infs(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                storage_driver_infs(&p, out);
            } else if p.extension().map(|x| x.eq_ignore_ascii_case("inf")).unwrap_or(false) {
                let c = inf_class(&p).to_lowercase();
                if c == "scsiadapter" || c == "hdc" {
                    out.push(p);
                }
            }
        }
    }
}

// ---------------- luong chuan bi ----------------

fn log(tx: &Sender<Msg>, m: &str) {
    let _ = tx.send(Msg::Log(format!("[{}] {}", now_hms(), m)));
}
fn prog(tx: &Sender<Msg>, p: f32, l: &str) {
    let _ = tx.send(Msg::Progress { pct: p, label: l.to_string() });
}

fn shrink_c(bytes: u64, tx: &Sender<Msg>) -> Result<char, String> {
    log(tx, &format!("Thu nhỏ C: {} và tạo phân vùng tạm {}...", fmt_size(bytes), TEMP_LABEL));
    let script = format!(
        r#"$ErrorActionPreference='Stop'
$p = Get-Partition -DriveLetter C
$orig = $p.Size
try {{ Resize-Partition -DriveLetter C -Size ($orig - {b}) }} catch {{ 'ERR_SHRINK|' + $_.Exception.Message; exit }}
try {{
  $np = New-Partition -DiskNumber $p.DiskNumber -Size ({b} - 16MB) -AssignDriveLetter
  $v = Format-Volume -Partition $np -FileSystem NTFS -NewFileSystemLabel '{lbl}' -Confirm:$false
  Start-Sleep -Seconds 2
  'OK|' + (Get-Partition -DiskNumber $np.DiskNumber -PartitionNumber $np.PartitionNumber).DriveLetter
}} catch {{
  $msg = $_.Exception.Message
  try {{ if ($np) {{ Remove-Partition -DiskNumber $np.DiskNumber -PartitionNumber $np.PartitionNumber -Confirm:$false }} }} catch {{}}
  try {{ $mx = (Get-PartitionSupportedSize -DriveLetter C).SizeMax; Resize-Partition -DriveLetter C -Size $mx }} catch {{}}
  'ERR_CREATE|' + $msg
}}"#,
        b = bytes,
        lbl = TEMP_LABEL
    );
    let (_, out) = run_ps(&script);
    let last = out.lines().map(|l| l.trim()).filter(|l| l.starts_with("OK|") || l.starts_with("ERR")).last().unwrap_or("").to_string();
    if let Some(l) = last.strip_prefix("OK|") {
        if let Some(c) = l.trim().chars().next() {
            log(tx, &format!("Đã tạo phân vùng tạm {}: ({}).", c, TEMP_LABEL));
            return Ok(c.to_ascii_uppercase());
        }
    }
    if last.starts_with("ERR_SHRINK") {
        return Err("Không thu nhỏ được C:. Ổ C: giữ nguyên — dọn bớt C: rồi bấm Kiểm tra lại, hoặc thêm 1 ổ khác.".into());
    }
    if last.starts_with("ERR_CREATE") {
        return Err(format!("Không tạo được phân vùng tạm, đã trả dung lượng lại cho C:. ({})", last.trim_start_matches("ERR_CREATE|")));
    }
    Err(format!("Thu nhỏ C: dừng giữa chừng. Mở mục Dọn dẹp để trả dung lượng lại cho C:. ({})", out.trim().lines().last().unwrap_or("")))
}

fn bcd_create(args: &[&str]) -> Result<String, String> {
    let (ok, out) = run_capture("bcdedit", args);
    match find_guid(&out) {
        Some(g) if ok => Ok(g),
        _ => Err(format!("bcdedit {} lỗi: {}", args.join(" "), out.trim())),
    }
}

fn bcd_set(guid: &str, args: &[&str]) -> Result<(), String> {
    let mut a = vec!["/set", guid];
    a.extend_from_slice(args);
    let (ok, out) = run_capture("bcdedit", &a);
    if ok { Ok(()) } else { Err(format!("bcdedit /set {} {} lỗi: {}", guid, args.join(" "), out.trim())) }
}

pub fn write_state(root: &Path, kv: &[(&str, String)]) {
    let mut s = String::from("{\n");
    for (i, (k, v)) in kv.iter().enumerate() {
        s.push_str(&format!("  \"{}\": \"{}\"{}\n", k, v.replace('\\', "\\\\").replace('"', "'"), if i + 1 < kv.len() { "," } else { "" }));
    }
    s.push_str("}\n");
    let _ = std::fs::write(root.join("nvd-state.json"), s);
}

pub fn run(o: Options, tx: Sender<Msg>) {
    std::thread::spawn(move || {
        let r = run_inner(&o, &tx);
        match r {
            Ok(msg) => {
                let _ = tx.send(Msg::Prepared { ok: true, msg });
            }
            Err(e) => {
                log(&tx, &format!("LỖI: {}", e));
                let _ = tx.send(Msg::Prepared { ok: false, msg: e });
            }
        }
    });
}

fn run_inner(o: &Options, tx: &Sender<Msg>) -> Result<String, String> {
    let sid = format!("{:x}", epoch_now());
    prog(tx, 0.01, "Bắt đầu chuẩn bị...");
    log(tx, &format!("NVD Toolkit — chuẩn bị cài {} (phiên bản {}, {}).", o.edition.name, o.edition.index, o.edition.arch));

    // 0) Noi chua file cai
    let (letter, temp_partition) = match &o.location {
        Location::Volume(c) => (*c, false),
        Location::Kept(c) => (*c, true),
        Location::ShrinkC(b) => {
            prog(tx, 0.02, "Thu nhỏ C: và tạo phân vùng tạm...");
            (shrink_c(*b, tx)?, true)
        }
        Location::None => return Err("Chưa chọn nơi chứa file cài tạm.".into()),
    };
    let root = PathBuf::from(format!("{}:\\{}", letter, SETUP_DIR));
    if root.exists() {
        log(tx, &format!("Xoá thư mục {} cũ...", root.display()));
        let _ = run_capture("cmd", &["/c", "rmdir", "/s", "/q", &root.to_string_lossy()]);
    }
    std::fs::create_dir_all(root.join("post")).map_err(|e| format!("Không tạo được {}: {}", root.display(), e))?;
    let rs = root.to_string_lossy().to_string();
    write_state(&root, &[("sid", sid.clone()), ("status", "preparing".into()), ("temp_partition", temp_partition.to_string())]);
    log(tx, &format!("Thư mục cài tạm: {}", rs));

    // 1) Mount ISO
    let mut src = o.source.clone();
    if src.is_iso {
        prog(tx, 0.04, "Mount ISO...");
        let fresh = crate::source::inspect(&src.path).map_err(|e| format!("Đọc lại ISO lỗi: {}", e))?;
        src = fresh;
    }

    // 2) Sao luu driver
    if o.backup_drivers {
        prog(tx, 0.06, "Sao lưu driver của máy này...");
        log(tx, "Sao lưu driver (dism /export-driver)...");
        let d = root.join("Drivers");
        let _ = std::fs::create_dir_all(&d);
        let (ok, out) = run_capture("dism", &["/online", "/export-driver", &format!("/destination:{}", d.display())]);
        if ok {
            log(tx, &format!("Sao lưu driver xong ({}).", fmt_size(dir_size(&d))));
        } else {
            log(tx, &format!("Sao lưu driver lỗi, bỏ qua: {}", out.trim().lines().last().unwrap_or("")));
        }
    }

    // 3) Wi-Fi
    if o.keep_wifi {
        let w = root.join("post").join("Wifi");
        let _ = std::fs::create_dir_all(&w);
        let (ok, _) = run_capture("netsh", &["wlan", "export", "profile", "key=clear", &format!("folder={}", w.display())]);
        let n = std::fs::read_dir(&w).map(|r| r.count()).unwrap_or(0);
        log(tx, &if ok && n > 0 { format!("Đã lưu {} mạng Wi-Fi để tự kết nối ở Win mới.", n) } else { "Không có mạng Wi-Fi nào để lưu.".to_string() });
    }

    // 4) Chep install.wim/esd
    let image_file = if src.image_kind == "ESD" { "install.esd" } else { "install.wim" };
    prog(tx, 0.12, "Chép bộ cài Windows...");
    log(tx, &format!("Chép {} ({})...", image_file, fmt_size(src.image_size)));
    if !copy_file_progress(&src.image_path, &root.join(image_file).to_string_lossy(), tx, 0.12, 0.62, "Chép bộ cài") {
        return Err("Chép file cài Windows thất bại (ổ đích đầy hoặc file ISO lỗi).".into());
    }

    // 5) sxs
    let mut netfx = o.netfx3;
    if netfx {
        if src.sxs.is_empty() {
            log(tx, "Bộ cài này không có gói .NET 3.5 — bật sau trong Windows mới.");
            netfx = false;
        } else {
            prog(tx, 0.63, "Chép gói .NET 3.5...");
            if !copy_dir(&src.sxs, &root.join("sxs").to_string_lossy()) {
                log(tx, "Chép gói .NET 3.5 lỗi — bỏ qua.");
                netfx = false;
            }
        }
    }

    // 6) boot.wim + boot.sdi
    prog(tx, 0.66, "Chuẩn bị môi trường cài (WinPE)...");
    let boot_dst = root.join("boot.wim");
    let mut boot_index = 1;
    if !src.boot_wim.is_empty() {
        if !copy_file_progress(&src.boot_wim, &boot_dst.to_string_lossy(), tx, 0.66, 0.70, "Chép boot.wim") {
            return Err("Chép boot.wim thất bại.".into());
        }
        boot_index = crate::source::boot_wim_index(&boot_dst.to_string_lossy());
    } else {
        log(tx, "Nguồn không có boot.wim — dùng môi trường khôi phục (WinRE) của máy.");
        let re = PathBuf::from(r"C:\Windows\System32\Recovery\Winre.wim");
        let mut disabled = false;
        if !re.exists() {
            let _ = run_capture("reagentc", &["/disable"]);
            disabled = true;
        }
        let ok = re.exists() && copy_file_progress(&re.to_string_lossy(), &boot_dst.to_string_lossy(), tx, 0.66, 0.70, "Chép WinRE");
        if disabled {
            let _ = run_capture("reagentc", &["/enable"]);
        }
        if !ok {
            return Err("Không tìm thấy boot.wim / WinRE. Hãy chọn file ISO thay vì WIM/ESD.".into());
        }
    }
    let _ = run_capture("attrib", &["-r", &boot_dst.to_string_lossy()]);
    let _ = run_capture("attrib", &["-r", &root.join(image_file).to_string_lossy()]);
    let sdi_src = [src.boot_sdi.clone(), r"C:\Windows\Boot\DVD\EFI\boot.sdi".into(), r"C:\Windows\Boot\DVD\PCAT\boot.sdi".into()]
        .into_iter()
        .find(|p| !p.is_empty() && Path::new(p).exists())
        .ok_or("Không tìm thấy boot.sdi.")?;
    std::fs::copy(&sdi_src, root.join("boot.sdi")).map_err(|e| format!("Chép boot.sdi lỗi: {}", e))?;
    let _ = run_capture("attrib", &["-r", &root.join("boot.sdi").to_string_lossy()]);

    // 7) Nap lenh NVD (+ driver o cung) vao boot.wim
    prog(tx, 0.72, "Nạp lệnh NVD vào WinPE...");
    let mnt = root.join("mount");
    let _ = run_capture("dism", &["/Cleanup-Mountpoints"]);
    let _ = std::fs::create_dir_all(&mnt);
    let (ok, out) = run_capture("dism", &["/Mount-Image", &format!("/ImageFile:{}", boot_dst.display()), &format!("/Index:{}", boot_index), &format!("/MountDir:{}", mnt.display())]);
    if !ok {
        return Err(format!("Không mount được boot.wim: {}", out.trim().lines().last().unwrap_or("")));
    }
    let sys32 = mnt.join("Windows").join("System32");
    let w1 = std::fs::write(sys32.join("winpeshl.ini"), winpeshl_ini());
    let w2 = std::fs::write(sys32.join("nvd-launch.cmd"), launch_cmd(&sid));
    if o.backup_drivers {
        let mut infs = Vec::new();
        storage_driver_infs(&root.join("Drivers"), &mut infs);
        for inf in &infs {
            let (ok, _) = run_capture("dism", &[&format!("/Image:{}", mnt.display()), "/Add-Driver", &format!("/Driver:{}", inf.display())]);
            log(tx, &format!("Nạp driver ổ cứng vào WinPE: {} {}", inf.file_name().unwrap_or_default().to_string_lossy(), if ok { "OK" } else { "(lỗi, bỏ qua)" }));
        }
    }
    let commit = w1.is_ok() && w2.is_ok();
    let (ok, out) = run_capture("dism", &["/Unmount-Image", &format!("/MountDir:{}", mnt.display()), if commit { "/Commit" } else { "/Discard" }]);
    let _ = std::fs::remove_dir_all(&mnt);
    if !commit {
        return Err("Không ghi được lệnh NVD vào boot.wim.".into());
    }
    if !ok {
        let _ = run_capture("dism", &["/Cleanup-Mountpoints"]);
        return Err(format!("Lưu boot.wim lỗi: {}", out.trim().lines().last().unwrap_or("")));
    }

    // 8) Tep sau cai dat
    prog(tx, 0.82, "Ghi unattend và tập lệnh sau cài đặt...");
    std::fs::write(root.join("unattend.xml"), &o.unattend_xml).map_err(|e| format!("Ghi unattend.xml lỗi: {}", e))?;
    std::fs::write(root.join("post").join("nvd_postinstall.ps1"), format!("\u{feff}{}", crate::POSTINSTALL_PS1)).map_err(|e| format!("{}", e))?;
    let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_string_lossy().to_string())).unwrap_or_default();
    let exe_name = std::env::current_exe().ok().and_then(|e| e.file_name().map(|n| n.to_string_lossy().to_string())).unwrap_or_default();
    std::fs::write(root.join("post").join("nvd_config.json"), postinstall_config(o, &rs, temp_partition, &exe_dir, &exe_name)).map_err(|e| format!("{}", e))?;
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::copy(&exe, root.join("post").join("nvd_toolkit.exe"));
    }
    if o.ultraviewer {
        log(tx, "Tải sẵn UltraViewer (nếu có mạng)...");
        let dst = root.join("post").join("UltraViewer_setup_en.exe");
        let _ = run_ps(&format!("try {{ Invoke-WebRequest -Uri 'https://www.ultraviewer.net/en/UltraViewer_setup_6.6_en.exe' -OutFile '{}' -UseBasicParsing -TimeoutSec 120 }} catch {{}}", ps_escape(&dst.to_string_lossy())));
    }
    let _ = std::fs::write(root.join("nvd_pe_gui.exe"), include_bytes!("../assets/nvd_pe_gui.exe"));
    let _ = std::fs::write(root.join("nvd_bg.bmp"), include_bytes!("../assets/nvd_bg.bmp"));
    std::fs::write(root.join(format!("nvd-{}.id", sid)), "NVD Toolkit").map_err(|e| format!("{}", e))?;

    // 9) Muc khoi dong
    prog(tx, 0.9, "Tạo mục khởi động NVD...");
    let (_, cur) = run_capture("bcdedit", &["/enum", "{current}", "/v"]);
    let old_guid = find_guid(&cur).unwrap_or_default();
    let uefi = is_uefi();
    let ram = bcd_create(&["/create", "/d", "NVD Ramdisk", "/device"])?;
    let cleanup_ram = |e: String| -> String {
        let _ = run_capture("bcdedit", &["/delete", &ram, "/f"]);
        e
    };
    let part = format!("partition={}:", letter);
    bcd_set(&ram, &["ramdisksdidevice", &part]).map_err(cleanup_ram)?;
    bcd_set(&ram, &["ramdisksdipath", &format!("\\{}\\boot.sdi", SETUP_DIR)]).map_err(cleanup_ram)?;
    let ldr = bcd_create(&["/create", "/d", BOOT_DESC, "/application", "osloader"]).map_err(cleanup_ram)?;
    let dev = format!("ramdisk=[{}:]\\{}\\boot.wim,{}", letter, SETUP_DIR, ram);
    let set_all = || -> Result<(), String> {
        bcd_set(&ldr, &["device", &dev])?;
        bcd_set(&ldr, &["osdevice", &dev])?;
        bcd_set(&ldr, &["path", if uefi { "\\Windows\\System32\\winload.efi" } else { "\\Windows\\System32\\winload.exe" }])?;
        bcd_set(&ldr, &["systemroot", "\\Windows"])?;
        bcd_set(&ldr, &["winpe", "yes"])?;
        bcd_set(&ldr, &["detecthal", "yes"])?;
        let (ok, out) = run_capture("bcdedit", &["/bootsequence", &ldr]);
        if !ok {
            return Err(format!("bcdedit /bootsequence lỗi: {}", out.trim()));
        }
        Ok(())
    };
    if let Err(e) = set_all() {
        let _ = run_capture("bcdedit", &["/delete", &ldr, "/f"]);
        let _ = run_capture("bcdedit", &["/delete", &ram, "/f"]);
        return Err(e);
    }
    log(tx, &format!("Mục khởi động \"{}\" {} ({}).", BOOT_DESC, ldr, if uefi { "UEFI" } else { "Legacy BIOS" }));

    // 10) Script WinPE + danh dau o dich
    let apply = apply_cmd(&ApplyParams {
        sid: &sid,
        image_file,
        index: o.edition.index,
        drivers: o.backup_drivers,
        netfx,
        block_encrypt: o.block_encrypt,
        no_fast_startup: o.no_fast_startup,
        no_onedrive: o.no_onedrive,
        loader_guid: &ldr,
        ramdisk_guid: &ram,
        old_guid: &old_guid,
    });
    std::fs::write(root.join("nvd-apply.cmd"), apply).map_err(|e| format!("{}", e))?;
    std::fs::write(format!("C:\\NVD_TARGET_{}.tag", sid), "NVD Toolkit - o se duoc cai lai").map_err(|e| format!("Không ghi được dấu ổ C: {}", e))?;
    write_state(
        &root,
        &[
            ("sid", sid.clone()),
            ("status", "ready".into()),
            ("temp_partition", temp_partition.to_string()),
            ("loader", ldr.clone()),
            ("ramdisk", ram.clone()),
            ("edition", o.edition.name.clone()),
        ],
    );
    if src.is_iso {
        crate::source::dismount_iso(&src.path);
    }
    prog(tx, 1.0, "Đã chuẩn bị xong.");
    log(tx, "Đã chuẩn bị xong. Khởi động lại để bắt đầu cài Windows.");
    if o.auto_reboot {
        let _ = run_capture("shutdown", &["/r", "/t", &o.reboot_delay.to_string(), "/c", "NVD Toolkit: khoi dong lai de cai Windows"]);
        log(tx, &format!("Máy sẽ khởi động lại sau {} giây (bấm Huỷ khởi động lại để dừng).", o.reboot_delay));
    }
    Ok(format!("Đã chuẩn bị xong trên {}:{}", letter, if o.auto_reboot { " — sắp khởi động lại." } else { " — bấm Khởi động lại để bắt đầu cài." }))
}
