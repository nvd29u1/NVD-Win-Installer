param([switch]$AppsOnly, [switch]$Stage2)
# NVD Toolkit - hoàn tất sau khi vào Windows mới (by NVD)
# Lần gọi đầu từ FirstLogonCommands: tách ra cửa sổ riêng rồi thoát ngay để Windows vào màn hình nền.
if (-not $AppsOnly -and -not $Stage2) {
  $wt = Get-Command wt.exe -ErrorAction SilentlyContinue
  if ($wt) {
    Start-Process wt.exe -ArgumentList "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Stage2"
  } else {
    try {
      $fonts = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts" -ErrorAction Stop
      $face = "Consolas"
      foreach ($f in @("Cascadia Mono", "Cascadia Code", "Consolas")) {
        if ($fonts.PSObject.Properties.Name -match "^$f") { $face = $f; break }
      }
      New-Item -Path "HKCU:\Console" -Force | Out-Null
      Set-ItemProperty -Path "HKCU:\Console" -Name "FaceName" -Value $face
      Set-ItemProperty -Path "HKCU:\Console" -Name "FontFamily" -Value 54
      Set-ItemProperty -Path "HKCU:\Console" -Name "FontSize" -Value 1048576
      Set-ItemProperty -Path "HKCU:\Console" -Name "CodePage" -Value 65001
    } catch { }
    Start-Process powershell.exe -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Stage2"
  }
  exit 0
}
$ErrorActionPreference = "Continue"
try { [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 } catch { }
$ProgressPreference = "SilentlyContinue"
try { & chcp.com 65001 | Out-Null } catch { }
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; [Console]::InputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }
$Host.UI.RawUI.WindowTitle = "NVD Toolkit - Hoàn tất cài đặt (by NVD)"
try { $Host.UI.RawUI.BackgroundColor = "Black"; $Host.UI.RawUI.ForegroundColor = "White"; Clear-Host } catch { }

$Dir = Join-Path $env:SystemDrive "NVD"
$LogFile = Join-Path $Dir "postinstall.log"
function Log([string]$m) {
  $line = "$(Get-Date -Format 'HH:mm:ss')  $m"
  Write-Host $line
  try { $line | Out-File -FilePath $LogFile -Append -Encoding utf8 } catch { }
}
$cfg = $null
try { $cfg = Get-Content (Join-Path $Dir "nvd_config.json") -Raw -Encoding UTF8 | ConvertFrom-Json } catch { }
if (-not $cfg) { Log "Không đọc được nvd_config.json - dừng."; Start-Sleep 10; exit 0 }

Write-Host ""
Write-Host "  =================================================="
Write-Host "     NVD TOOLKIT - HOÀN TẤT CÀI ĐẶT WINDOWS (by NVD)"
Write-Host "  =================================================="
Write-Host ""

function Test-Net {
  try { $r = Invoke-WebRequest -Uri "https://ninite.com/" -Method Head -UseBasicParsing -TimeoutSec 10; return $true } catch { return $false }
}

function Connect-SavedWifi {
  $wf = Join-Path $Dir "Wifi"
  if (-not (Test-Path $wf)) { return }
  $files = Get-ChildItem -Path $wf -Filter "*.xml" -ErrorAction SilentlyContinue
  if (-not $files) { return }
  Log "Nạp $($files.Count) mạng Wi-Fi đã lưu..."
  foreach ($f in $files) { netsh wlan add profile filename="$($f.FullName)" user=all | Out-Null }
  foreach ($f in $files) {
    try { $name = ([xml](Get-Content $f.FullName -Raw)).WLANProfile.name } catch { $name = $f.BaseName }
    netsh wlan connect name="$name" | Out-Null
    for ($i = 0; $i -lt 15; $i++) { Start-Sleep 1; if ((netsh wlan show interfaces) -match "^\s*State\s*:\s*connected") { Log "Đã kết nối Wi-Fi $name."; break } }
    if ((netsh wlan show interfaces) -match "^\s*State\s*:\s*connected") { break }
  }
  # Xoá file chứa mật khẩu Wi-Fi dạng chữ
  Remove-Item $wf -Recurse -Force -ErrorAction SilentlyContinue
}

function Remove-Bloat {
  Log "Gỡ Copilot, Teams, Outlook mới cài sẵn..."
  $names = @("Microsoft.Copilot", "Microsoft.Windows.Ai.Copilot.Provider", "MicrosoftWindows.Client.CoPilot", "MSTeams", "MicrosoftTeams", "Microsoft.OutlookForWindows")
  foreach ($n in $names) {
    Get-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -eq $n } | ForEach-Object { Remove-AppxProvisionedPackage -Online -PackageName $_.PackageName -ErrorAction SilentlyContinue | Out-Null }
    Get-AppxPackage -AllUsers -Name $n -ErrorAction SilentlyContinue | ForEach-Object { Remove-AppxPackage -Package $_.PackageFullName -AllUsers -ErrorAction SilentlyContinue }
  }
  foreach ($root in @("HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsCopilot", "HKCU:\Software\Policies\Microsoft\Windows\WindowsCopilot")) {
    New-Item -Path $root -Force -ErrorAction SilentlyContinue | Out-Null
    Set-ItemProperty -Path $root -Name "TurnOffWindowsCopilot" -Value 1 -Type DWord -ErrorAction SilentlyContinue
  }
  New-Item -Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Communications" -Force -ErrorAction SilentlyContinue | Out-Null
  Set-ItemProperty -Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Communications" -Name "ConfigureChatAutoInstall" -Value 0 -Type DWord -ErrorAction SilentlyContinue
}

function Remove-OneDrive {
  Log "Gỡ OneDrive..."
  Get-Process OneDrive -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  foreach ($p in @("$env:SystemRoot\System32\OneDriveSetup.exe", "$env:SystemRoot\SysWOW64\OneDriveSetup.exe", "$env:LOCALAPPDATA\Microsoft\OneDrive\OneDriveSetup.exe")) {
    if (Test-Path $p) { Start-Process $p -ArgumentList "/uninstall" -Wait -WindowStyle Hidden -ErrorAction SilentlyContinue }
  }
  Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "OneDriveSetup" -ErrorAction SilentlyContinue
  Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "OneDrive" -ErrorAction SilentlyContinue
}

function Stop-Encryption {
  try {
    $v = Get-BitLockerVolume -MountPoint $env:SystemDrive -ErrorAction Stop
    if ($v.VolumeStatus -ne "FullyDecrypted") { Log "Windows đã tự mã hoá ổ - đang tắt..."; Disable-BitLocker -MountPoint $env:SystemDrive -ErrorAction SilentlyContinue | Out-Null }
  } catch { }
}

function Start-UltraViewer([string]$exe) {
  try {
    $s = New-Object -ComObject WScript.Shell
    $l = $s.CreateShortcut("$env:PUBLIC\Desktop\UltraViewer.lnk"); $l.TargetPath = $exe; $l.Save()
  } catch { }
  try {
    Set-ItemProperty -Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run" -Name "UltraViewer" -Value "`"$exe`""
  } catch { }
  $hash = ""
  if ($cfg.ultra_password) {
    if ($cfg.ultra_password -match "^[0-9a-fA-F]{32}$") { $hash = $cfg.ultra_password.ToLower() }
    elseif ($cfg.ultra_password -eq "11111111") { $hash = "f2ecd41d2a7eafec299fa922e73d3746" }
  }
  if ($hash) {
    try {
      New-Item -Path "HKLM:\SOFTWARE\WOW6432Node\UltraViewer" -Force | Out-Null
      Set-ItemProperty -Path "HKLM:\SOFTWARE\WOW6432Node\UltraViewer" -Name "custompassword" -Value $hash
    } catch { }
  }
  try { Start-Process -FilePath $exe } catch { }
  Log "Đã bật UltraViewer, tự chạy cùng Windows."
  if ($cfg.ultra_password -or $cfg.tg_token) {
    $id = ""
    for ($i = 0; $i -lt 60 -and -not $id; $i++) { Start-Sleep -Seconds 3; $id = Get-UltraId }
    if ($id) { Log "UltraViewer ID: $id" } else { Log "UltraViewer ID: xem trên cửa sổ UltraViewer." }
    if ($cfg.ultra_password) {
      if ($hash) {
        Log "Mật khẩu cố định: $($cfg.ultra_password) (đã đặt tự động, lần sau vào thẳng bằng ID trên)."
      } else {
        Log "Mật khẩu cố định cần đặt: $($cfg.ultra_password)"
        Log "Bấm biểu tượng chìa khoá vàng trong UltraViewer, nhập mật khẩu trên để lần sau vào thẳng."
      }
    }
    if ($cfg.tg_token -and $cfg.tg_chat) {
      $msg = "NVD Toolkit: máy $env:COMPUTERNAME cài xong.`nUltraViewer ID: $(if ($id) { $id } else { 'chưa lấy được, xem trên máy' })"
      if ($hash) { $msg += "`nMật khẩu: $($cfg.ultra_password)" }
      if (Send-Telegram $msg) {
        Log "Đã gửi ID về Telegram."
        try {
          $cfgPath = Join-Path $Dir "nvd_config.json"
          $raw = Get-Content $cfgPath -Raw -Encoding UTF8
          $raw = $raw -replace '"tg_token": "[^"]*"', '"tg_token": ""'
          Set-Content -Path $cfgPath -Value $raw -Encoding UTF8
        } catch { }
      } else { Log "Chưa gửi được ID về Telegram (kiểm tra mạng, token, chat ID)." }
    }
  }
}
function Send-Telegram([string]$text) {
  for ($i = 0; $i -lt 10; $i++) {
    try {
      $body = @{ chat_id = $cfg.tg_chat; text = $text }
      Invoke-RestMethod -Uri "https://api.telegram.org/bot$($cfg.tg_token)/sendMessage" -Method Post -Body $body -TimeoutSec 20 | Out-Null
      return $true
    } catch { Start-Sleep -Seconds 15 }
  }
  return $false
}
function Get-UltraId {
  try {
    $pid2 = (Get-ItemProperty -Path "HKLM:\SOFTWARE\WOW6432Node\UltraViewer" -Name "PreferID" -ErrorAction Stop).PreferID
    if ($pid2 -match "^\d{9}$") { return $pid2 }
  } catch { }
  $cands = @()
  foreach ($k in @("HKLM:\SOFTWARE\WOW6432Node\UltraViewer", "HKLM:\SOFTWARE\UltraViewer", "HKCU:\Software\UltraViewer", "HKCU:\Software\VB and VBA Program Settings\UltraViewer_Desktop")) {
    try {
      $v = Get-ItemProperty -Path $k -ErrorAction Stop
      $v.PSObject.Properties | ForEach-Object { $cands += "$k :: $($_.Name)=$($_.Value)" }
    } catch { }
  }
  foreach ($f in @("$env:APPDATA\UltraViewer\Reg.ini", "$env:APPDATA\UltraViewer\Reg2.ini")) {
    if (Test-Path $f) { try { $cands += "$f ::`n" + (Get-Content $f -Raw) } catch { } }
  }
  $dump = $cands -join "`n"
  try { $dump | Out-File -FilePath (Join-Path $Dir "ultra_config_dump.txt") -Encoding utf8 } catch { }
  $m = [regex]::Matches($dump, "\b\d{9}\b")
  if ($m.Count -gt 0) { return $m[0].Value }
  return ""
}
function Install-UltraViewer {
  foreach ($pf in @($env:ProgramFiles, ${env:ProgramFiles(x86)})) {
    if ($pf -and (Test-Path (Join-Path $pf "UltraViewer\UltraViewer.exe"))) {
      Log "UltraViewer đã có."
      Start-UltraViewer (Join-Path $pf "UltraViewer\UltraViewer.exe")
      return $true
    }
  }
  $setup = Join-Path $Dir "UltraViewer_setup_en.exe"
  if (-not ((Test-Path $setup) -and ((Get-Item $setup).Length -gt 1000000))) {
    if (-not (Test-Net)) { return $false }
    Log "Tải UltraViewer..."
    try { Invoke-WebRequest -Uri "https://www.ultraviewer.net/en/UltraViewer_setup_6.6_en.exe" -OutFile $setup -UseBasicParsing -TimeoutSec 180 } catch { }
  }
  if (-not ((Test-Path $setup) -and ((Get-Item $setup).Length -gt 1000000))) { Log "Không tải được UltraViewer."; return $false }
  Log "Cài UltraViewer..."
  $p = Start-Process -FilePath $setup -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -Wait -PassThru
  Log "UltraViewer cài xong (mã $($p.ExitCode)), đang chờ file chương trình..."
  $exe = $null
  for ($i = 0; $i -lt 40 -and -not $exe; $i++) {
    $cands = @(
      "$env:ProgramFiles\UltraViewer\UltraViewer_Desktop.exe",
      "${env:ProgramFiles(x86)}\UltraViewer\UltraViewer_Desktop.exe",
      "$env:ProgramFiles\UltraViewer\UltraViewer.exe",
      "${env:ProgramFiles(x86)}\UltraViewer\UltraViewer.exe",
      "$env:LOCALAPPDATA\UltraViewer\UltraViewer.exe",
      "$env:LOCALAPPDATA\Programs\UltraViewer\UltraViewer.exe",
      "C:\UltraViewer\UltraViewer.exe"
    )
    $exe = $cands | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $exe) {
      # doc duong dan tu loi tat tren Desktop
      foreach ($lnk in @("$env:PUBLIC\Desktop\UltraViewer.lnk", "$env:USERPROFILE\Desktop\UltraViewer.lnk")) {
        if (Test-Path $lnk) {
          try {
            $t = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk).TargetPath
            if ($t -and (Test-Path $t)) { $exe = $t; break }
          } catch { }
        }
      }
    }
    if (-not $exe) {
      # doc InstallLocation tu registry go cai dat
      foreach ($k in @("HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*", "HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*", "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*")) {
        try {
          $loc = Get-ItemProperty $k -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -match "UltraViewer" -and $_.InstallLocation } | Select-Object -First 1 -ExpandProperty InstallLocation
          if ($loc) {
            $cand = Join-Path $loc "UltraViewer_Desktop.exe"
            if (-not (Test-Path $cand)) { $cand = Join-Path $loc "UltraViewer.exe" }
            if (Test-Path $cand) { $exe = $cand; break }
          }
        } catch { }
      }
    }
    if (-not $exe) { Start-Sleep 3 }
  }
  if ($exe) { Log "UltraViewer tại: $exe"; Start-UltraViewer $exe } else { Log "Chưa tìm thấy UltraViewer.exe sau khi cài." }
  return [bool]$exe
}



# --- Dieu khien cua so bang Win32: tim nut/chu trong cua so cua tien trinh ---
try {
  Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class NvdWin {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  static string Text(IntPtr h) { var sb = new StringBuilder(512); GetWindowText(h, sb, 512); return sb.ToString(); }
  static string Cls(IntPtr h) { var sb = new StringBuilder(256); GetClassName(h, sb, 256); return sb.ToString(); }
  public static List<IntPtr> TopWindows(int pid) {
    var list = new List<IntPtr>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == (uint)pid && IsWindowVisible(h)) list.Add(h); return true; }, IntPtr.Zero);
    return list;
  }
  public static bool ClickButton(int pid, string[] names) {
    foreach (var top in TopWindows(pid)) {
      bool clicked = false;
      EnumChildWindows(top, (h, l) => {
        string t = Text(h).Trim().TrimStart('&');
        foreach (var n in names) {
          if (string.Equals(t, n, StringComparison.OrdinalIgnoreCase)) {
            SendMessage(h, 0x00F5, IntPtr.Zero, IntPtr.Zero); // BM_CLICK
            clicked = true;
            return false;
          }
        }
        return true;
      }, IntPtr.Zero);
      if (clicked) return true;
    }
    return false;
  }
  public static bool HasChildText(int pid, string prefix) {
    foreach (var top in TopWindows(pid)) {
      bool found = false;
      if (Text(top).StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) return true;
      EnumChildWindows(top, (h, l) => {
        if (Text(h).StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) { found = true; return false; }
        return true;
      }, IntPtr.Zero);
      if (found) return true;
    }
    return false;
  }
  public static void CloseTop(int pid) {
    foreach (var top in TopWindows(pid)) SendMessage(top, 0x0010, IntPtr.Zero, IntPtr.Zero); // WM_CLOSE
  }
}
"@ -ErrorAction SilentlyContinue
} catch { }
function Install-PortableZip([string]$name, [string]$url, [string]$exeName) {
  $dest = Join-Path $env:LOCALAPPDATA $name
  $zip = Join-Path $Dir "$name.zip"
  Log "Tải $name..."
  $ok = $false
  for ($i = 1; $i -le 3 -and -not $ok; $i++) {
    try { Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing -TimeoutSec 180 -UserAgent "Mozilla/5.0 (Windows NT 10.0; Win64; x64)"; $ok = (Test-Path $zip) -and ((Get-Item $zip).Length -gt 50000) } catch { }
    if (-not $ok) { Start-Sleep 10 }
  }
  if (-not $ok) { Log "Không tải được $name."; return $false }
  try {
    if (Test-Path $dest) { Remove-Item $dest -Recurse -Force -ErrorAction SilentlyContinue }
    Expand-Archive -Path $zip -DestinationPath $dest -Force
  } catch { Log "Không giải nén được $name."; return $false }
  $exe = Get-ChildItem -Path $dest -Filter $exeName -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
  if (-not $exe) { Log "Không thấy $exeName trong gói $name."; return $false }
  try {
    $sh = New-Object -ComObject WScript.Shell
    $l = $sh.CreateShortcut("$env:PUBLIC\Desktop\$name.lnk"); $l.TargetPath = $exe; $l.Save()
  } catch { }
  try { Set-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name $name -Value "`"$exe`"" } catch { }
  try {
    Start-Process -FilePath $exe | Out-Null
    $procName = [IO.Path]::GetFileNameWithoutExtension($exe)
    for ($i = 0; $i -lt 10; $i++) {
      Start-Sleep 3
      $done = $false
      foreach ($pr in @(Get-Process -Name $procName -ErrorAction SilentlyContinue)) {
        try { if ([NvdWin]::ClickButton($pr.Id, @("Đóng", "Close", "OK"))) { $done = $true } } catch { }
      }
      if ($done) { break }
    }
  } catch { }
  Remove-Item $zip -Force -ErrorAction SilentlyContinue
  Log "Đã cài $name, tự chạy cùng Windows."
  return $true
}
function Install-Zalo {
  $setup = Join-Path $Dir "ZaloSetup.exe"
  Log "Tải Zalo PC..."
  $ok = $false
  for ($i = 1; $i -le 3 -and -not $ok; $i++) {
    try { Invoke-WebRequest -Uri "https://zalo.me/download/zalo-pc" -OutFile $setup -UseBasicParsing -TimeoutSec 300 -UserAgent "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/120 Safari/537.36"; $ok = (Test-Path $setup) -and ((Get-Item $setup).Length -gt 1000000) } catch { }
    if (-not $ok) { Start-Sleep 10 }
  }
  if (-not $ok) { Log "Không tải được Zalo PC."; return $false }
  Log "Cài Zalo PC..."
  $p = Start-Process -FilePath $setup -ArgumentList "/S" -PassThru
  if (-not $p.WaitForExit(300000)) { Log "Zalo PC cài lâu, bỏ qua chờ." }
  Remove-Item $setup -Force -ErrorAction SilentlyContinue
  Log "Đã cài Zalo PC."
  return $true
}
function Install-ExtraApps {
  $allOk = $true
  if ($cfg.evkey) { if (-not (Install-PortableZip "EVKey" "https://github.com/lamquangminh/EVKey/releases/download/Release/EVKey.zip" "EVKey64.exe")) { $allOk = $false } }
  if ($cfg.unikey) { if (-not (Install-PortableZip "UniKey" "https://www.unikey.org/assets/release/unikey46RC2-230919-win64.zip" "UniKeyNT.exe")) { $allOk = $false } }
  if ($cfg.zalo) { if (-not (Install-Zalo)) { $allOk = $false } }
  return $allOk
}
function Install-Ninite {
  $apps = @($cfg.ninite)
  if ($apps.Count -eq 0) { return $true }
  $url = "https://ninite.com/" + ($apps -join "-") + "/ninite.exe"
  $exe = Join-Path $Dir "ninite.exe"
  Log "Tải Ninite cho $($apps.Count) ứng dụng: $($apps -join ', ')"
  $ok = $false
  for ($i = 1; $i -le 3 -and -not $ok; $i++) {
    try { Invoke-WebRequest -Uri $url -OutFile $exe -UseBasicParsing -TimeoutSec 180 -UserAgent "Mozilla/5.0 (Windows NT 10.0; Win64; x64)"; $ok = (Test-Path $exe) -and ((Get-Item $exe).Length -gt 100000) } catch { }
    if (-not $ok) { Start-Sleep 10 }
  }
  if (-not $ok) { Log "Không tải được Ninite."; return $false }
  Log "Ninite đang cài ứng dụng (tự chạy, không cần bấm)..."
  $p = Start-Process -FilePath $exe -PassThru
  $deadline = (Get-Date).AddMinutes(90)
  $lastCpu = -1; $idleSince = $null
  try { Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes -ErrorAction SilentlyContinue } catch { }
  while (-not $p.HasExited -and (Get-Date) -lt $deadline) {
    Start-Sleep 5
    try { $p.Refresh(); $t = $p.MainWindowTitle } catch { $t = "" }
    if ($t -match "Finished|Done|Complete|Hoàn") { Start-Sleep 3; try { $p.CloseMainWindow() | Out-Null } catch { }; break }
    # Ninite hien chu Finished trong than cua so, tieu de van la Ninite
    try {
      if ([NvdWin]::HasChildText($p.Id, "Finished")) {
        Start-Sleep 3
        try { [NvdWin]::CloseTop($p.Id) } catch { }
        break
      }
    } catch { }
  }
  if (-not $p.HasExited) { Start-Sleep 5; try { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } catch { } }
  Remove-Item $exe -Force -ErrorAction SilentlyContinue
  Log "Ninite xong."
  return $true
}

function Wait-Net([int]$minutes) {
  if (Test-Net) { return $true }
  Log "Đang chờ có mạng (tối đa $minutes phút)..."
  $end = (Get-Date).AddMinutes($minutes)
  while ((Get-Date) -lt $end) { Start-Sleep 10; if (Test-Net) { Log "Đã có mạng."; return $true } }
  return $false
}

function Retry-NextLogon {
  $cmd = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$Dir\nvd_postinstall.ps1`" -AppsOnly"
  New-Item -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce" -Force -ErrorAction SilentlyContinue | Out-Null
  Set-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce" -Name "NVD-Apps" -Value $cmd -ErrorAction SilentlyContinue
  Log "Ứng dụng đang chờ mạng - NVD Toolkit thử lại ở lần đăng nhập sau."
}

# ---------------- chạy ----------------
if (-not $AppsOnly) {
  Log "Bắt đầu hoàn tất cài đặt."
  if ($cfg.block_encrypt) { Stop-Encryption }
  if ($cfg.no_fast_startup) { powercfg /h off 2>$null | Out-Null }
  if ($cfg.remove_bloat) { Remove-Bloat }
  if ($cfg.no_onedrive) { Remove-OneDrive }
  if ($cfg.wifi) { Connect-SavedWifi }
}

$needNet = (@($cfg.ninite).Count -gt 0) -or $cfg.ultraviewer -or $cfg.evkey -or $cfg.unikey -or $cfg.zalo
$pending = $false
if ($needNet) {
  if (Wait-Net 10) {
    if ($cfg.ultraviewer) { if (-not (Install-UltraViewer)) { $pending = $true } }
    if (-not (Install-ExtraApps)) { $pending = $true }
    if (-not (Install-Ninite)) { $pending = $true }
  } else { $pending = $true }
}
if ($pending) { Retry-NextLogon }

if (-not $AppsOnly) {
  # Mở NVD Toolkit để giữ / xoá phân vùng tạm và dọn file cài tạm
  $tk = Join-Path $Dir "nvd_toolkit.exe"
  if (Test-Path $tk) { Start-Process $tk -ArgumentList "--after-setup" -ErrorAction SilentlyContinue }
}
Log "NVD Toolkit: xong. Cửa sổ tự đóng sau 15 giây."
Start-Sleep 15
exit 0
