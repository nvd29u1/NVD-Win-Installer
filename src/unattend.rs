// Tao unattend.xml (Dien nhanh) hoac kiem tra + bo sung file unattend.xml cua nguoi dung.
// Tool tu cai Windows len o C (Apply-Image), nen pass windowsPE trong file bi bo qua.

pub const POST_CMD: &str = r#"powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Normal -File "%SystemDrive%\NVD\nvd_postinstall.ps1""#;
const NS: &str = r#"xmlns="urn:schemas-microsoft-com:unattend""#;

#[derive(Clone, Debug, Default)]
pub struct Locale {
    pub input: String,  // 0409:00000409
    pub system: String, // vi-VN
    pub user: String,   // vi-VN
    pub tz: String,     // SE Asia Standard Time
}

pub fn current_locale() -> Locale {
    let (_, out) = crate::sys::run_ps(
        "$il = (Get-WinUserLanguageList)[0].InputMethodTips[0]; \"$il|$((Get-WinSystemLocale).Name)|$((Get-Culture).Name)|$((Get-TimeZone).Id)\"",
    );
    let line = out.lines().map(|l| l.trim()).filter(|l| l.contains('|')).last().unwrap_or("").to_string();
    let p: Vec<&str> = line.split('|').collect();
    let g = |i: usize, d: &str| p.get(i).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| d.to_string());
    Locale { input: g(0, "0409:00000409"), system: g(1, "en-US"), user: g(2, "en-US"), tz: g(3, "SE Asia Standard Time") }
}

pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

pub fn valid_computer_name(n: &str) -> Result<(), String> {
    let n = n.trim();
    if n == "*" {
        return Ok(());
    }
    if n.is_empty() || n.len() > 15 {
        return Err("Tên máy phải từ 1 đến 15 ký tự.".into());
    }
    if !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("Tên máy chỉ gồm chữ không dấu, số và dấu gạch ngang.".into());
    }
    if n.chars().all(|c| c.is_ascii_digit()) {
        return Err("Tên máy không được toàn số.".into());
    }
    if n.starts_with('-') || n.ends_with('-') {
        return Err("Tên máy không được bắt đầu/kết thúc bằng dấu gạch ngang.".into());
    }
    Ok(())
}

pub fn valid_user_name(n: &str) -> Result<(), String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 20 {
        return Err("Tên tài khoản phải từ 1 đến 20 ký tự.".into());
    }
    if n.chars().any(|c| "\"/\\[]:;|=,+*?<>@".contains(c)) {
        return Err("Tên tài khoản không được chứa ký tự \" / \\ [ ] : ; | = , + * ? < > @".into());
    }
    let low = n.to_lowercase();
    if ["administrator", "guest", "defaultaccount", "system", "none"].contains(&low.as_str()) {
        return Err("Tên tài khoản này Windows đã dùng sẵn, hãy chọn tên khác.".into());
    }
    Ok(())
}

fn comp(name: &str, arch: &str, body: &str) -> String {
    format!(
        "    <component name=\"{name}\" processorArchitecture=\"{arch}\" publicKeyToken=\"31bf3856ad364e35\" language=\"neutral\" versionScope=\"nonSxS\" xmlns:wcm=\"http://schemas.microsoft.com/WMIConfig/2002/State\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\n{body}    </component>\n"
    )
}

fn oobe_block() -> &'static str {
    "        <OOBE>\n          <HideEULAPage>true</HideEULAPage>\n          <HideOEMRegistrationScreen>true</HideOEMRegistrationScreen>\n          <HideOnlineAccountScreens>true</HideOnlineAccountScreens>\n          <HideWirelessSetupInOOBE>true</HideWirelessSetupInOOBE>\n          <HideLocalAccountScreen>true</HideLocalAccountScreen>\n          <ProtectYourPC>3</ProtectYourPC>\n        </OOBE>\n"
}

fn first_logon_block() -> String {
    format!(
        "        <FirstLogonCommands>\n          <SynchronousCommand wcm:action=\"add\">\n            <Order>1</Order>\n            <CommandLine>{}</CommandLine>\n            <Description>NVD Toolkit - hoan tat sau cai dat</Description>\n            <RequiresUserInput>false</RequiresUserInput>\n          </SynchronousCommand>\n        </FirstLogonCommands>\n",
        xml_escape(POST_CMD)
    )
}

fn intl_body(l: &Locale) -> String {
    format!(
        "      <InputLocale>{}</InputLocale>\n      <SystemLocale>{}</SystemLocale>\n      <UserLocale>{}</UserLocale>\n",
        xml_escape(&l.input),
        xml_escape(&l.system),
        xml_escape(&l.user)
    )
}

/// Unattend kieu "Dien nhanh": 1 tai khoan quan tri, dang nhap tu dong 1 lan,
/// bo qua tai khoan Microsoft + man hinh mang, chay lenh sau cai dat.
pub fn quick_fill(user: &str, pass: &str, pc: &str, arch: &str, l: &Locale) -> String {
    let user_x = xml_escape(user.trim());
    let pass_x = xml_escape(pass);
    let pc = pc.trim();
    let spec = comp(
        "Microsoft-Windows-Shell-Setup",
        arch,
        &format!("      <ComputerName>{}</ComputerName>\n      <TimeZone>{}</TimeZone>\n", xml_escape(if pc.is_empty() { "*" } else { pc }), xml_escape(&l.tz)),
    );
    let spec_intl = comp("Microsoft-Windows-International-Core", arch, &intl_body(l));
    let oobe_intl = comp("Microsoft-Windows-International-Core", arch, &intl_body(l));
    let shell = comp(
        "Microsoft-Windows-Shell-Setup",
        arch,
        &format!(
            "      <UserAccounts>\n        <LocalAccounts>\n          <LocalAccount wcm:action=\"add\">\n            <Name>{u}</Name>\n            <DisplayName>{u}</DisplayName>\n            <Group>Administrators</Group>\n            <Password>\n              <Value>{p}</Value>\n              <PlainText>true</PlainText>\n            </Password>\n          </LocalAccount>\n        </LocalAccounts>\n      </UserAccounts>\n      <AutoLogon>\n        <Username>{u}</Username>\n        <Enabled>true</Enabled>\n        <LogonCount>1</LogonCount>\n        <Password>\n          <Value>{p}</Value>\n          <PlainText>true</PlainText>\n        </Password>\n      </AutoLogon>\n{oobe}{flc}      <TimeZone>{tz}</TimeZone>\n",
            u = user_x,
            p = pass_x,
            oobe = oobe_block().replace("        <", "      <").replace("      </OOBE>", "      </OOBE>"),
            flc = first_logon_block().replace("\n        ", "\n      ").replacen("        <FirstLogonCommands>", "      <FirstLogonCommands>", 1),
            tz = xml_escape(&l.tz)
        ),
    );
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- Tao boi NVD Toolkit (by NVD) -->\n<unattend {NS}>\n  <settings pass=\"specialize\">\n{spec}{spec_intl}  </settings>\n  <settings pass=\"oobeSystem\">\n{oobe_intl}{shell}  </settings>\n</unattend>\n"
    )
}

// ---------------- kiem tra + bo sung file cua nguoi dung ----------------

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub ok: bool,
    pub error: String,
    pub xml: String,
    pub changes: Vec<String>,   // nhung gi tool thay doi trong file
    pub accounts: Vec<String>,  // tai khoan trong file
    pub autologon: String,      // tai khoan dang nhap tu dong lan dau
    pub region_from_file: bool,
    pub components: usize,
    pub first_logon_cmds: usize,
}

fn fail(msg: &str) -> Report {
    Report { ok: false, error: msg.to_string(), ..Default::default() }
}

pub fn decode_bytes(b: &[u8]) -> Result<String, String> {
    if b.is_empty() {
        return Err("file trống".into());
    }
    if b.len() > 512 * 1024 {
        return Err("file quá lớn (tối đa 512 KB)".into());
    }
    let s = if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8(b[3..].to_vec()).map_err(|_| "file không phải văn bản UTF-8 / UTF-16".to_string())?
    } else if b.starts_with(&[0xFF, 0xFE]) {
        let u: Vec<u16> = b[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16(&u).map_err(|_| "file không phải văn bản UTF-8 / UTF-16".to_string())?
    } else if b.starts_with(&[0xFE, 0xFF]) {
        let u: Vec<u16> = b[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16(&u).map_err(|_| "file không phải văn bản UTF-8 / UTF-16".to_string())?
    } else {
        String::from_utf8(b.to_vec()).map_err(|_| "file không phải văn bản UTF-8 / UTF-16".to_string())?
    };
    Ok(s)
}

/// Kiem tra the dong/mo can bang. Tra ve so dong loi neu sai.
fn check_well_formed(s: &str) -> Result<(), usize> {
    let mut stack: Vec<String> = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    let line_at = |pos: usize| s[..pos.min(s.len())].matches('\n').count() + 1;
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        if s[i..].starts_with("<!--") {
            match s[i..].find("-->") {
                Some(e) => { i += e + 3; continue; }
                None => return Err(line_at(i)),
            }
        }
        if s[i..].starts_with("<![CDATA[") {
            match s[i..].find("]]>") {
                Some(e) => { i += e + 3; continue; }
                None => return Err(line_at(i)),
            }
        }
        if s[i..].starts_with("<?") {
            match s[i..].find("?>") {
                Some(e) => { i += e + 2; continue; }
                None => return Err(line_at(i)),
            }
        }
        // tim '>' ket thuc the (bo qua '>' trong dau nhay)
        let mut j = i + 1;
        let mut q: u8 = 0;
        while j < b.len() {
            let c = b[j];
            if q != 0 {
                if c == q { q = 0; }
            } else if c == b'"' || c == b'\'' {
                q = c;
            } else if c == b'>' {
                break;
            } else if c == b'<' {
                return Err(line_at(j));
            }
            j += 1;
        }
        if j >= b.len() {
            return Err(line_at(i));
        }
        let inner = &s[i + 1..j];
        if let Some(name) = inner.strip_prefix('/') {
            let name = name.trim().to_string();
            match stack.pop() {
                Some(top) if top == name => {}
                _ => return Err(line_at(i)),
            }
        } else if !inner.ends_with('/') {
            let name: String = inner.chars().take_while(|c| !c.is_whitespace() && *c != '/').collect();
            if name.is_empty() {
                return Err(line_at(i));
            }
            stack.push(name);
        }
        i = j + 1;
    }
    if stack.is_empty() { Ok(()) } else { Err(line_at(s.len())) }
}

fn find_ci_from(h: &str, needle: &str, from: usize) -> Option<usize> {
    if from > h.len() {
        return None;
    }
    let hl = h[from..].to_ascii_lowercase();
    hl.find(&needle.to_ascii_lowercase()).map(|p| p + from)
}

/// Vi tri the mo `<tag` (dung ten the, khong khop tien to) tu `from`.
fn find_open(h: &str, tag: &str, from: usize) -> Option<usize> {
    let mut f = from;
    loop {
        let p = find_ci_from(h, &format!("<{}", tag), f)?;
        let after = h[p + tag.len() + 1..].chars().next().unwrap_or(' ');
        if after == '>' || after == '/' || after.is_whitespace() {
            return Some(p);
        }
        f = p + 1;
    }
}

/// (bat dau the mo, sau the dong) cua phan tu `tag` dau tien trong [from, to).
fn element(h: &str, tag: &str, from: usize, to: usize) -> Option<(usize, usize)> {
    let s = find_open(h, tag, from)?;
    if s >= to {
        return None;
    }
    let gt = s + h[s..].find('>')?;
    if h[..gt].ends_with('/') {
        return Some((s, gt + 1));
    }
    let close = format!("</{}>", tag);
    let e = find_ci_from(h, &close, gt)?;
    let end = e + close.len();
    if end > to { None } else { Some((s, end)) }
}

fn inner_text(h: &str, tag: &str, from: usize, to: usize) -> Option<String> {
    let (s, e) = element(h, tag, from, to)?;
    let gt = s + h[s..].find('>')? + 1;
    let close_len = tag.len() + 3;
    if e < gt + close_len { return Some(String::new()); }
    Some(h[gt..e - close_len].trim().to_string())
}

/// Moi khoi <settings pass="X"> ... </settings>
fn settings_blocks(h: &str) -> Vec<(String, usize, usize)> {
    let mut v = Vec::new();
    let mut f = 0;
    while let Some((s, e)) = element(h, "settings", f, h.len()) {
        let head_end = s + h[s..].find('>').unwrap_or(0);
        let head = &h[s..head_end];
        let pass = head.split("pass=").nth(1).map(|x| x.trim_matches(|c| c == '"' || c == '\'' || c == ' ').split(['"', '\'']).next().unwrap_or("").to_string()).unwrap_or_default();
        v.push((pass, s, e));
        f = e;
    }
    v
}

fn components_in(h: &str, from: usize, to: usize) -> Vec<(String, usize, usize)> {
    let mut v = Vec::new();
    let mut f = from;
    while let Some((s, e)) = element(h, "component", f, to) {
        let head_end = s + h[s..].find('>').unwrap_or(0);
        let head = &h[s..head_end];
        let name = head.split("name=").nth(1).map(|x| x.trim_start_matches(['"', '\'']).split(['"', '\'']).next().unwrap_or("").to_string()).unwrap_or_default();
        v.push((name, s, e));
        f = e;
    }
    v
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        if c == b'=' || c.is_ascii_whitespace() { continue; }
        let v = T.iter().position(|&x| x == c)? as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Mat khau trong <Password>: PlainText true => giu nguyen; false => base64 UTF-16LE + hau to.
fn read_password(h: &str, from: usize, to: usize, suffix: &str) -> String {
    let Some((ps, pe)) = element(h, "Password", from, to) else { return String::new() };
    let val = inner_text(h, "Value", ps, pe).unwrap_or_default();
    let plain = inner_text(h, "PlainText", ps, pe).unwrap_or_else(|| "true".into());
    if plain.eq_ignore_ascii_case("false") {
        if let Some(bytes) = b64_decode(&val) {
            let u: Vec<u16> = bytes.chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let s = String::from_utf16_lossy(&u);
            return xml_escape(s.strip_suffix(suffix).unwrap_or(&s));
        }
        return String::new();
    }
    // gia tri da escape XML trong file — tra ve nguyen dang de ghi lai nguyen dang
    val
}

pub fn check_and_patch(bytes: &[u8], arch: &str, l: &Locale) -> Report {
    let text = match decode_bytes(bytes) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let low = text.to_lowercase();
    if low.contains("<!doctype") {
        return fail("file có khai báo DOCTYPE (không hỗ trợ)");
    }
    if let Err(line) = check_well_formed(&text) {
        return fail(&format!("lỗi XML ở dòng {}", line));
    }
    if find_open(&text, "unattend", 0).is_none() {
        return fail("không phải file unattend của Windows");
    }
    if low.replace(char::is_whitespace, "").contains("<mode>audit</mode>") {
        return fail("file khởi động vào chế độ Audit, lệnh sau cài đặt sẽ không chạy");
    }
    let mut x = text.clone();
    // bo khai bao encoding cu (ghi lai UTF-8)
    if x.trim_start().starts_with("<?xml") {
        if let Some(e) = x.find("?>") {
            x = x[e + 2..].trim_start().to_string();
        }
    }
    let mut changes: Vec<String> = Vec::new();

    // Kiem tra component trung trong cung 1 pass
    for (pass, s, e) in settings_blocks(&x) {
        let comps = components_in(&x, s, e);
        let mut seen: Vec<String> = Vec::new();
        for (n, _, _) in &comps {
            if seen.iter().any(|z| z.eq_ignore_ascii_case(n)) {
                return fail(&format!("file khai báo component {} hai lần (pass {})", n, pass));
            }
            seen.push(n.clone());
        }
    }

    // 1) Bo pass windowsPE + offlineServicing (tool tu cai len o C)
    let mut removed_pe = false;
    loop {
        let blocks = settings_blocks(&x);
        let Some((_, s, e)) = blocks.into_iter().find(|(p, _, _)| p.eq_ignore_ascii_case("windowsPE") || p.eq_ignore_ascii_case("offlineServicing")) else { break };
        x.replace_range(s..e, "");
        removed_pe = true;
    }
    if removed_pe {
        changes.push("- Bỏ phần windowsPE (chia ổ, chọn bản) — Toolkit tự cài lên ổ C:".into());
    }

    // 2) Kien truc
    let mut arch_changed = false;
    let mut out = String::new();
    let mut rest = x.as_str();
    while let Some(p) = rest.find("processorArchitecture=\"") {
        let start = p + "processorArchitecture=\"".len();
        let Some(q) = rest[start..].find('"') else { break };
        let val = &rest[start..start + q];
        if !val.eq_ignore_ascii_case(arch) {
            arch_changed = true;
        }
        out.push_str(&rest[..start]);
        out.push_str(arch);
        rest = &rest[start + q..];
    }
    out.push_str(rest);
    x = out;
    if arch_changed {
        changes.push(format!("- File dành cho kiến trúc khác — đã đổi thành {} cho khớp phiên bản đã chọn", arch));
    }

    // 3) Product key
    let mut keys = 0;
    while let Some((s, e)) = element(&x, "ProductKey", 0, x.len()) {
        x.replace_range(s..e, "");
        keys += 1;
    }
    if keys > 0 {
        changes.push("- Đã bỏ product key trong file — kích hoạt Windows sau".into());
    }

    // 4) Bo lenh cu cua Toolkit (lan chay truoc) o moi noi
    let mut old_cmds = 0;
    for tag in ["SynchronousCommand", "RunSynchronousCommand", "AsynchronousCommand"] {
        let mut f = 0;
        while let Some((s, e)) = element(&x, tag, f, x.len()) {
            let blk = x[s..e].to_lowercase();
            if blk.contains("nvd_postinstall") {
                x.replace_range(s..e, "");
                old_cmds += 1;
                f = s;
            } else {
                f = e;
            }
        }
    }
    if old_cmds > 0 {
        changes.push(format!("- Bỏ {} lệnh cũ của Toolkit trong file", old_cmds));
    }

    // 5) Ten may
    if let Some(n) = inner_text(&x, "ComputerName", 0, x.len()) {
        if valid_computer_name(&n).is_err() {
            return fail(&format!("tên máy trong file không hợp lệ: \"{}\"", n));
        }
    }

    // 6) Pass oobeSystem + component Shell-Setup
    if !settings_blocks(&x).iter().any(|(p, _, _)| p.eq_ignore_ascii_case("oobeSystem")) {
        let pos = find_ci_from(&x, "</unattend>", 0).unwrap_or(x.len());
        x.insert_str(pos, "  <settings pass=\"oobeSystem\">\n  </settings>\n");
    }
    let oobe = settings_blocks(&x).into_iter().find(|(p, _, _)| p.eq_ignore_ascii_case("oobeSystem")).unwrap();
    let mut comps = components_in(&x, oobe.1, oobe.2);
    if !comps.iter().any(|(n, _, _)| n.eq_ignore_ascii_case("Microsoft-Windows-Shell-Setup")) {
        let pos = find_ci_from(&x, "</settings>", oobe.1).unwrap();
        x.insert_str(pos, &comp("Microsoft-Windows-Shell-Setup", arch, ""));
    }
    // Vung/ngon ngu
    let oobe = settings_blocks(&x).into_iter().find(|(p, _, _)| p.eq_ignore_ascii_case("oobeSystem")).unwrap();
    comps = components_in(&x, oobe.1, oobe.2);
    let region_from_file = comps.iter().any(|(n, _, _)| n.eq_ignore_ascii_case("Microsoft-Windows-International-Core"));
    if !region_from_file {
        let pos = find_ci_from(&x, "</settings>", oobe.1).unwrap();
        x.insert_str(pos, &comp("Microsoft-Windows-International-Core", arch, &intl_body(l)));
    }

    // Lam viec trong component Shell-Setup cua oobeSystem
    let shell_range = |x: &str| -> (usize, usize) {
        let o = settings_blocks(x).into_iter().find(|(p, _, _)| p.eq_ignore_ascii_case("oobeSystem")).unwrap();
        let c = components_in(x, o.1, o.2).into_iter().find(|(n, _, _)| n.eq_ignore_ascii_case("Microsoft-Windows-Shell-Setup")).unwrap();
        (c.1, c.2)
    };
    let close_of = |x: &str, s: usize, e: usize| -> usize { x[s..e].rfind("</").map(|p| s + p).unwrap_or(e) };

    // Mui gio
    {
        let (s, e) = shell_range(&x);
        let has_tz = settings_blocks(&x).iter().any(|(_, bs, be)| element(&x, "TimeZone", *bs, *be).is_some());
        if !has_tz {
            let pos = close_of(&x, s, e);
            x.insert_str(pos, &format!("      <TimeZone>{}</TimeZone>\n", xml_escape(&l.tz)));
        }
    }

    // 7) Tai khoan
    let mut accounts: Vec<(String, bool, String)> = Vec::new(); // (ten, admin, mat khau dang ghi)
    let mut plain_count = 0usize;
    {
        let mut f = 0;
        while let Some((s, e)) = element(&x, "LocalAccount", f, x.len()) {
            let name = inner_text(&x, "Name", s, e).unwrap_or_default();
            let group = inner_text(&x, "Group", s, e).unwrap_or_default();
            let pw = read_password(&x, s, e, "Password");
            let plain = element(&x, "Password", s, e).and_then(|(ps, pe)| inner_text(&x, "PlainText", ps, pe)).map(|v| !v.eq_ignore_ascii_case("false")).unwrap_or(false);
            if plain && !pw.is_empty() {
                plain_count += 1;
            }
            accounts.push((name, group.to_lowercase().contains("administrators"), pw));
            f = e;
        }
    }
    let builtin_admin = element(&x, "AdministratorPassword", 0, x.len()).is_some();
    let autologon_user;
    let (s, e) = shell_range(&x);
    if let Some((as_, ae)) = element(&x, "AutoLogon", s, e) {
        autologon_user = inner_text(&x, "Username", as_, ae).unwrap_or_default();
        let count: u32 = inner_text(&x, "LogonCount", as_, ae).and_then(|c| c.parse().ok()).unwrap_or(1);
        if let Some((cs, ce)) = element(&x, "LogonCount", as_, ae) {
            if count > 1 {
                x.replace_range(cs..ce, "<LogonCount>1</LogonCount>");
                changes.push(format!("- File đăng nhập tự động {} lần — đổi thành 1 lần", count));
            }
        } else {
            let pos = close_of(&x, as_, ae);
            x.insert_str(pos, "  <LogonCount>1</LogonCount>\n      ");
        }
        let (s2, e2) = shell_range(&x);
        if let Some((as2, ae2)) = element(&x, "AutoLogon", s2, e2) {
            if let Some((es, ee)) = element(&x, "Enabled", as2, ae2) {
                if !x[es..ee].to_lowercase().contains("true") {
                    x.replace_range(es..ee, "<Enabled>true</Enabled>");
                }
            }
        }
    } else {
        let admin = accounts.iter().find(|a| a.1).cloned();
        let (user, pw) = match admin {
            Some(a) => (a.0, a.2),
            None if builtin_admin => ("Administrator".to_string(), {
                let (ps, pe) = element(&x, "AdministratorPassword", 0, x.len()).unwrap();
                let v = inner_text(&x, "Value", ps, pe).unwrap_or_default();
                let plain = inner_text(&x, "PlainText", ps, pe).unwrap_or_else(|| "true".into());
                if plain.eq_ignore_ascii_case("false") {
                    b64_decode(&v).map(|b| {
                        let u: Vec<u16> = b.chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                        let s = String::from_utf16_lossy(&u);
                        xml_escape(s.strip_suffix("AdministratorPassword").unwrap_or(&s))
                    }).unwrap_or_default()
                } else { v }
            }),
            None => return fail("file không có tài khoản quản trị viên cục bộ cho lần đăng nhập đầu"),
        };
        let pos = close_of(&x, s, e);
        x.insert_str(
            pos,
            &format!("      <AutoLogon>\n        <Username>{}</Username>\n        <Enabled>true</Enabled>\n        <LogonCount>1</LogonCount>\n        <Password>\n          <Value>{}</Value>\n          <PlainText>true</PlainText>\n        </Password>\n      </AutoLogon>\n", xml_escape(&user), pw),
        );
        autologon_user = user;
        changes.push("+ Đăng nhập tự động 1 lần".into());
    }

    // 8) OOBE: bo qua tai khoan Microsoft + man hinh mang
    {
        let (s, e) = shell_range(&x);
        if let Some((os, oe)) = element(&x, "OOBE", s, e) {
            let mut add = String::new();
            for (tag, val) in [("HideOnlineAccountScreens", "true"), ("HideWirelessSetupInOOBE", "true"), ("HideEULAPage", "true"), ("ProtectYourPC", "3")] {
                if element(&x, tag, os, oe).is_none() {
                    add.push_str(&format!("  <{t}>{v}</{t}>\n        ", t = tag, v = val));
                }
            }
            if !add.is_empty() {
                let pos = close_of(&x, os, oe);
                x.insert_str(pos, &add);
            }
        } else {
            let pos = close_of(&x, s, e);
            x.insert_str(pos, oobe_block());
        }
        changes.push("+ Bỏ qua màn hình tài khoản Microsoft và kết nối mạng".into());
    }

    // 9) FirstLogonCommands: lenh sau cai dat chay dau tien
    let mut flc_count = 0;
    {
        let (s, e) = shell_range(&x);
        if let Some((fs, fe)) = element(&x, "FirstLogonCommands", s, e) {
            // dem + tang Order
            let mut f = fs;
            let mut orders: Vec<(usize, usize, u32)> = Vec::new();
            while let Some((cs, ce)) = element(&x, "SynchronousCommand", f, fe) {
                let ord = inner_text(&x, "Order", cs, ce).and_then(|o| o.parse::<u32>().ok());
                match ord {
                    Some(o) => {
                        let (os, oe) = element(&x, "Order", cs, ce).unwrap();
                        orders.push((os, oe, o));
                    }
                    None => return fail("một lệnh trong file không có Order hợp lệ"),
                }
                flc_count += 1;
                f = ce;
            }
            for (os, oe, o) in orders.into_iter().rev() {
                x.replace_range(os..oe, &format!("<Order>{}</Order>", o + 1));
            }
            let gt = fs + x[fs..].find('>').unwrap() + 1;
            let cmd = format!(
                "\n          <SynchronousCommand wcm:action=\"add\">\n            <Order>1</Order>\n            <CommandLine>{}</CommandLine>\n            <Description>NVD Toolkit - hoan tat sau cai dat</Description>\n            <RequiresUserInput>false</RequiresUserInput>\n          </SynchronousCommand>",
                xml_escape(POST_CMD)
            );
            x.insert_str(gt, &cmd);
        } else {
            let pos = close_of(&x, s, e);
            x.insert_str(pos, &first_logon_block());
        }
        changes.insert(0, "+ Thêm lệnh sau cài đặt (chạy đầu tiên khi đăng nhập)".into());
    }
    // wcm namespace phai co tren component Shell-Setup
    {
        let (s, _) = shell_range(&x);
        let head_end = s + x[s..].find('>').unwrap();
        if !x[s..head_end].contains("xmlns:wcm") {
            x.insert_str(head_end, " xmlns:wcm=\"http://schemas.microsoft.com/WMIConfig/2002/State\"");
        }
    }

    let plain_pw = plain_count;
    if plain_pw > 0 {
        changes.push(format!("- {} mật khẩu dạng chữ thường trong file đã được che khi hiển thị", plain_pw));
    }
    if check_well_formed(&x).is_err() {
        return fail("Toolkit không thêm được phần bắt buộc vào file này");
    }
    let total_comps: usize = settings_blocks(&x).iter().map(|(_, s, e)| components_in(&x, *s, *e).len()).sum();
    let final_xml = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n{}", x);
    if final_xml.len() > 600 * 1024 {
        return fail("file quá lớn sau khi thêm phần bắt buộc");
    }
    Report {
        ok: true,
        error: String::new(),
        xml: final_xml,
        changes,
        accounts: accounts.iter().map(|a| format!("{}{}", a.0, if a.1 { " (quản trị viên)" } else { "" })).collect(),
        autologon: autologon_user,
        region_from_file,
        components: total_comps,
        first_logon_cmds: flc_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quick_is_well_formed() {
        let l = Locale { input: "0409:00000409".into(), system: "vi-VN".into(), user: "vi-VN".into(), tz: "SE Asia Standard Time".into() };
        let x = quick_fill("NVD", "a&b", "NVD-PC", "amd64", &l);
        assert!(check_well_formed(&x).is_ok(), "{}", x);
        let r = check_and_patch(x.as_bytes(), "amd64", &l);
        assert!(r.ok, "{}", r.error);
    }
}
