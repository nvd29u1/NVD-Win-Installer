// Giao dien WinPE cua NVD Toolkit: nen lon Doctor Doom + cac buoc cai + thanh tien trinh.
// Chay trong WinPE, doc status.txt va dism_out.txt trong thu muc NVDSetup (tham so 1).
#![windows_subsystem = "windows"]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const STEPS: [&str; 6] = [
    "Định dạng ổ đích (NTFS)",
    "Giải nén Windows",
    "Chép unattend.xml",
    "Driver và thành phần",
    "Tối ưu trước khi vào Windows",
    "Tạo khởi động cho Windows mới",
];

struct State {
    root: PathBuf,
    step: i32, // 0..=7 (7 = xong)
    state: String,
    msg: String,
    pct: f32, // phan tram DISM, -1 neu chua co
    start_tick: u64,
}

static ST: Mutex<Option<State>> = Mutex::new(None);

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn read_status() {
    let mut guard = ST.lock().unwrap();
    let st = match guard.as_mut() {
        Some(s) => s,
        None => return,
    };
    if let Ok(txt) = std::fs::read_to_string(st.root.join("status.txt")) {
        let line = txt.trim().to_string();
        let parts: Vec<&str> = line.splitn(3, '|').collect();
        if parts.len() == 3 {
            st.step = parts[0].trim().parse().unwrap_or(st.step);
            st.state = parts[1].trim().to_string();
            st.msg = parts[2].trim().to_string();
        }
    }
    // phan tram DISM tu dism_out.txt (dong cuoi chua %)
    if st.step == 2 {
        if let Ok(txt) = std::fs::read_to_string(st.root.join("dism_out.txt")) {
            let mut last: f32 = -1.0;
            for tok in txt.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '%')) {
                if let Some(num) = tok.strip_suffix('%') {
                    if let Ok(v) = num.parse::<f32>() {
                        if (0.0..=100.0).contains(&v) {
                            last = v;
                        }
                    }
                }
            }
            if last >= 0.0 {
                st.pct = last;
            }
        }
    }
}

unsafe fn draw(hwnd: HWND, hdc: HDC) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);

    // dem doi de khong nhap nhay
    let mem = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem, bmp);

    // nen den xanh
    let bg_brush = CreateSolidBrush(0x00130E06); // BGR cua #06130B
    FillRect(mem, &rc, bg_brush);
    DeleteObject(bg_brush);

    // anh nen lon
    let root = {
        let g = ST.lock().unwrap();
        g.as_ref().map(|s| s.root.clone()).unwrap_or_default()
    };
    let bg_path = root.join("nvd_bg.bmp");
    let bg_w = wide(&bg_path.to_string_lossy());
    let himg = LoadImageW(
        std::ptr::null_mut(),
        bg_w.as_ptr(),
        IMAGE_BITMAP,
        0,
        0,
        LR_LOADFROMFILE,
    );
    if !himg.is_null() {
        let mut bm: BITMAP = std::mem::zeroed();
        GetObjectW(himg, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _);
        let src = CreateCompatibleDC(mem);
        let old_src = SelectObject(src, himg);
        SetStretchBltMode(mem, HALFTONE);
        StretchBlt(mem, 0, 0, w, h, src, 0, 0, bm.bmWidth, bm.bmHeight, SRCCOPY);
        SelectObject(src, old_src);
        DeleteDC(src);
        DeleteObject(himg);
    }

    let (step, state, msg, pct, elapsed) = {
        let g = ST.lock().unwrap();
        match g.as_ref() {
            Some(s) => (
                s.step,
                s.state.clone(),
                s.msg.clone(),
                s.pct,
                (GetTickCount64() - s.start_tick) / 1000,
            ),
            None => (0, String::new(), String::new(), -1.0, 0),
        }
    };

    // bang dieu khien o duoi
    let pw = (w * 4 / 5).min(980);
    let ph = 330;
    let px = (w - pw) / 2;
    let py = h - ph - 36;
    let panel = RECT { left: px, top: py, right: px + pw, bottom: py + ph };
    let panel_brush = CreateSolidBrush(0x000F1A08); // #081A0F dang BGR
    FillRect(mem, &panel, panel_brush);
    DeleteObject(panel_brush);
    let pen = CreatePen(PS_SOLID, 2, 0x0050C832); // xanh la #32C850 BGR
    let old_pen = SelectObject(mem, pen);
    let null_brush = GetStockObject(NULL_BRUSH);
    let old_brush = SelectObject(mem, null_brush);
    Rectangle(mem, px, py, px + pw, py + ph);
    SelectObject(mem, old_brush);
    SelectObject(mem, old_pen);
    DeleteObject(pen);

    SetBkMode(mem, TRANSPARENT as i32);
    let font_title = CreateFontW(-30, 0, 0, 0, 700, 0, 0, 0, 0, 0, 0, 0, 0, wide("Segoe UI").as_ptr());
    let font_step = CreateFontW(-21, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, wide("Segoe UI").as_ptr());
    let font_step_b = CreateFontW(-21, 0, 0, 0, 700, 0, 0, 0, 0, 0, 0, 0, 0, wide("Segoe UI").as_ptr());
    let font_small = CreateFontW(-17, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, wide("Segoe UI").as_ptr());

    let tx = px + 28;
    // tieu de
    let old_font = SelectObject(mem, font_title);
    SetTextColor(mem, 0x0078FF50); // #50FF78 BGR
    let title = wide("NVD TOOLKIT - CÀI WINDOWS TỰ ĐỘNG");
    let mut trc = RECT { left: tx, top: py + 16, right: px + pw - 28, bottom: py + 56 };
    DrawTextW(mem, title.as_ptr(), -1, &mut trc, DT_LEFT | DT_SINGLELINE);

    // cac buoc, 2 cot
    for i in 0..6 {
        let col = (i % 2) as i32;
        let row = (i / 2) as i32;
        let x = tx + col * (pw / 2 - 14);
        let y = py + 66 + row * 32;
        let (mark, color, bold) = if step > i as i32 + 1 || state == "done" {
            ("✓", 0x0078FF50u32, false)
        } else if step == i as i32 + 1 {
            ("▶", 0x00FFFFFFu32, true)
        } else {
            ("•", 0x009A9A9Au32, false)
        };
        SelectObject(mem, if bold { font_step_b } else { font_step });
        SetTextColor(mem, color);
        let line = wide(&format!("{}  [{}/6] {}", mark, i + 1, STEPS[i]));
        let mut lrc = RECT { left: x, top: y, right: x + pw / 2 - 28, bottom: y + 30 };
        DrawTextW(mem, line.as_ptr(), -1, &mut lrc, DT_LEFT | DT_SINGLELINE);
    }

    // thanh tien trinh
    let bar_y = py + 176;
    let bar_w = pw - 56;
    let bar_h = 22;
    let track = RECT { left: tx, top: bar_y, right: tx + bar_w, bottom: bar_y + bar_h };
    let track_brush = CreateSolidBrush(0x00282828);
    FillRect(mem, &track, track_brush);
    DeleteObject(track_brush);
    let overall: f32 = if state == "done" || step >= 7 {
        1.0
    } else if step == 2 && pct >= 0.0 {
        (1.0 + pct / 100.0) / 6.0
    } else if step >= 1 {
        (step as f32 - 0.5) / 6.0
    } else {
        0.02
    };
    let fill_w = (bar_w as f32 * overall.clamp(0.0, 1.0)) as i32;
    if fill_w > 0 {
        let fill = RECT { left: tx, top: bar_y, right: tx + fill_w, bottom: bar_y + bar_h };
        let fill_brush = CreateSolidBrush(0x0050C832);
        FillRect(mem, &fill, fill_brush);
        DeleteObject(fill_brush);
    }

    // dong trang thai + thoi gian
    SelectObject(mem, font_step_b);
    // Dong trang thai tu so buoc, full tieng Viet co dau (msg tu script khong dau, khong hien)
    let _ = &msg;
    let (status_text, status_color) = if state == "done" {
        ("HOÀN TẤT. Khởi động lại vào Windows mới...".to_string(), 0x0078FF50u32)
    } else if state == "error" {
        (format!("LỖI ở bước {}/6 (nhấn ESC để xem cửa sổ lệnh)", step.max(1)), 0x005050FFu32)
    } else if state == "stopped" {
        ("Đã dừng. Máy sẽ quay lại Windows cũ sau 30 giây (nhấn ESC để xem cửa sổ lệnh).".to_string(), 0x0050C8FFu32)
    } else if step == 2 && pct >= 0.0 {
        (format!("Đang giải nén Windows... {:.1}%", pct), 0x00FFFFFFu32)
    } else if (1..=6).contains(&step) {
        (format!("{}...", STEPS[(step - 1) as usize]), 0x00FFFFFFu32)
    } else {
        ("Đang chuẩn bị...".to_string(), 0x00FFFFFFu32)
    };
    SetTextColor(mem, status_color);
    let st_w = wide(&status_text);
    let mut src_rc = RECT { left: tx, top: bar_y + 34, right: px + pw - 28, bottom: bar_y + 66 };
    DrawTextW(mem, st_w.as_ptr(), -1, &mut src_rc, DT_LEFT | DT_SINGLELINE);

    SelectObject(mem, font_small);
    SetTextColor(mem, 0x00B4B4B4);
    let hint = wide(&format!(
        "Thời gian đã chạy: {:02}:{:02}    •    Nhấn ESC để xem cửa sổ lệnh    •    Không tắt máy trong lúc cài",
        elapsed / 60,
        elapsed % 60
    ));
    let mut hrc = RECT { left: tx, top: py + ph - 40, right: px + pw - 28, bottom: py + ph - 12 };
    DrawTextW(mem, hint.as_ptr(), -1, &mut hrc, DT_LEFT | DT_SINGLELINE);

    SelectObject(mem, old_font);
    DeleteObject(font_title);
    DeleteObject(font_step);
    DeleteObject(font_step_b);
    DeleteObject(font_small);

    BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem);
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            draw(hwnd, hdc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_TIMER => {
            read_status();
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_KEYDOWN => {
            if wp == 0x1B {
                // ESC: dong giao dien, de lai cua so lenh
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn main() {
    let root = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    unsafe {
        *ST.lock().unwrap() = Some(State {
            root,
            step: 0,
            state: "run".into(),
            msg: String::new(),
            pct: -1.0,
            start_tick: GetTickCount64(),
        });
        read_status();

        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("NvdPeGui");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc);
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            class.as_ptr(),
            wide("NVD Toolkit").as_ptr(),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            sw,
            sh,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        SetForegroundWindow(hwnd);
        SetTimer(hwnd, 1, 500, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
