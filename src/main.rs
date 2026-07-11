#![windows_subsystem = "windows"]

use std::path::PathBuf;
use std::ptr;
use chrono::Utc;
use rusqlite::Connection;
use windows::core::{w, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const ID_TRAY: u32 = 1;
const ID_TIMER: usize = 1;
const WM_TRAY: u32 = WM_APP;

struct State {
    conn: Connection,
    nid: NOTIFYICONDATAW,
    green_icon: HICON,
    red_icon: HICON,
}

fn data_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .unwrap_or_else(|_| format!(r"{}\AppData\Local", std::env::var("USERPROFILE").unwrap_or_default()));
    PathBuf::from(base).join("foreground-logger")
}

fn get_foreground() -> (String, String) {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return (String::new(), String::new());
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return (String::new(), String::new());
        }
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (String::new(), String::new());
        };
        let mut buf = [0u16; 260];
        let mut sz = 260u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut sz);
        let _ = CloseHandle(h);
        if r.is_ok() && sz > 0 {
            let full = String::from_utf16_lossy(&buf[..sz as usize]);
            let name = std::path::Path::new(&full)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| full.clone());
            (name, full)
        } else {
            (String::new(), String::new())
        }
    }
}

fn is_active() -> bool {
    unsafe {
        let mut lii = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut lii).as_bool() {
            GetTickCount().wrapping_sub(lii.dwTime) < 1500
        } else {
            false
        }
    }
}

unsafe fn make_icon(green: bool) -> HICON {
    let dc = GetDC(HWND::default());
    if dc.0.is_null() {
        return HICON::default();
    }
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = 16;
    bmi.bmiHeader.biHeight = -16;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;
    let mut pv = ptr::null_mut();
    let cbmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut pv, HANDLE::default(), 0).unwrap();
    let _ = ReleaseDC(HWND::default(), dc);
    if cbmp.0.is_null() || pv.is_null() {
        return HICON::default();
    }
    let pix = std::slice::from_raw_parts_mut(pv as *mut u32, 256);
    let (r, g) = if green { (0u32, 220u32) } else { (220u32, 0u32) };
    for y in 0..16i32 {
        for x in 0..16i32 {
            let dx = x - 8;
            let dy = y - 8;
            let d = dx * dx + dy * dy;
            let i = (y * 16 + x) as usize;
            if d <= 36 {
                pix[i] = 0xFF000000 | g << 8 | r;
            } else if d <= 49 {
                let a = (((7.0 - (d as f64).sqrt()) / 1.0) * 255.0) as u32;
                pix[i] = (a << 24) | g << 8 | r;
            } else {
                pix[i] = 0;
            }
        }
    }
    let mask = [0xFFu8; 32];
    let hmask = CreateBitmap(16, 16, 1, 1, Some(mask.as_ptr() as _));
    if hmask.0.is_null() {
        let _ = DeleteObject(cbmp);
        return HICON::default();
    }
    let icon = CreateIconIndirect(&ICONINFO {
        fIcon: BOOL(1),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hmask,
        hbmColor: cbmp,
    })
    .unwrap();
    let _ = DeleteObject(cbmp);
    let _ = DeleteObject(hmask);
    icon
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_CREATE {
            return LRESULT(0);
        }
        let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if p == 0 {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let s = &mut *(p as *mut State);
        match msg {
            WM_TIMER => {
                let active = is_active();
                let (pname, full_path) = get_foreground();
                let ts = Utc::now().timestamp();
                let _ = s.conn.execute(
                    "INSERT INTO activity(timestamp,process_name,window_title,mouse_active) VALUES(?1,?2,?3,?4)",
                    rusqlite::params![ts, pname, full_path, active as i32],
                );
                s.nid.hIcon = if active { s.green_icon } else { s.red_icon };
                let _ = Shell_NotifyIconW(NIM_MODIFY, &s.nid);
                LRESULT(0)
            }
            WM_TRAY => {
                let code = lp.0 as u32;
                if code == WM_LBUTTONUP || code == WM_RBUTTONUP {
                    let hm = CreatePopupMenu().unwrap();
                    let _ = AppendMenuW(hm, MENU_ITEM_FLAGS(0), 1001, w!("退出"));
                    let mut pt = POINT { x: 0, y: 0 };
                    let _ = GetCursorPos(&mut pt);
                    let _ = SetForegroundWindow(hwnd);
                    let _ = TrackPopupMenu(hm, TPM_LEFTALIGN | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, None);
                    let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
                    let _ = DestroyMenu(hm);
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                if (wp.0 as u32 & 0xFFFF) == 1001 {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &s.nid);
                    let _ = DestroyIcon(s.green_icon);
                    let _ = DestroyIcon(s.red_icon);
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = Shell_NotifyIconW(NIM_DELETE, &s.nid);
                let _ = DestroyIcon(s.green_icon);
                let _ = DestroyIcon(s.red_icon);
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

fn main() {
    let d = data_dir();
    let _ = std::fs::create_dir_all(&d);
    let conn = Connection::open(d.join("activity.db")).expect("Failed to open database");
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS activity(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            timestamp INTEGER NOT NULL,
            process_name TEXT NOT NULL DEFAULT '',
            window_title TEXT NOT NULL DEFAULT '',
            mouse_active INTEGER NOT NULL DEFAULT 0
        );
        PRAGMA journal_mode=WAL;
        PRAGMA synchronous=NORMAL;",
    )
    .expect("Failed to initialize database");
    unsafe {
        let hi = GetModuleHandleW(None).unwrap();
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: hi.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap(),
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as *mut std::ffi::c_void),
            lpszClassName: w!("FGLogger"),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hw = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("FGLogger"),
            w!(""),
            WS_OVERLAPPEDWINDOW,
            0, 0, 0, 0, None, None, hi, None,
        )
        .unwrap();
        let _ = ShowWindow(hw, SW_HIDE);
        let green_icon = make_icon(true);
        let red_icon = make_icon(false);
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hw;
        nid.uID = ID_TRAY;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = green_icon;
        let tip = "Foreground Logger\0";
        for (i, c) in tip.encode_utf16().enumerate() {
            if i < 128 {
                nid.szTip[i] = c;
            }
        }
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        let state = Box::into_raw(Box::new(State { conn, nid, green_icon, red_icon }));
        SetWindowLongPtrW(hw, GWLP_USERDATA, state as isize);
        SetTimer(hw, ID_TIMER, 1000, None);
        loop {
            let mut m = MSG::default();
            let ret = GetMessageW(&mut m, None, 0, 0);
            if ret == BOOL(-1) || !ret.as_bool() {
                break;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let p = GetWindowLongPtrW(hw, GWLP_USERDATA);
        if p != 0 {
            drop(Box::from_raw(p as *mut State));
        }
    }
}
