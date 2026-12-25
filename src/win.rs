use crate::renderer::Screen;
pub use std::ptr::{null, null_mut};
use windows_sys::Win32::Security::*;
pub use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::*, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    w,
};
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(null()) }
}
pub fn application_icon(small: bool) -> HICON {
    const ICON: *const u16 = 101usize as *const u16;
    unsafe {
        let icon = if small {
            LoadImageW(
                instance(),
                ICON,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_SHARED,
            ) as HICON
        } else {
            LoadIconW(instance(), ICON)
        };
        if icon.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            icon
        }
    }
}
pub fn message(title: &str, body: &str, flags: u32) -> i32 {
    unsafe { MessageBoxW(null_mut(), wide(body).as_ptr(), wide(title).as_ptr(), flags) }
}
pub struct Owned(pub HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}
pub fn token(process: HANDLE) -> (bool, bool) {
    unsafe {
        let mut h = null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut h) == 0 {
            return (false, false);
        }
        let token = Owned(h);
        let query = |kind| {
            let mut data = 0u32;
            let mut len = 0;
            GetTokenInformation(token.0, kind, (&mut data as *mut u32).cast(), 4, &mut len) != 0
                && data != 0
        };
        (query(TokenElevation), query(TokenUIAccess))
    }
}
pub fn class(hwnd: HWND) -> String {
    unsafe {
        let mut name = [0; 128];
        let n = GetClassNameW(hwnd, name.as_mut_ptr(), 128);
        String::from_utf16_lossy(&name[..n as usize])
    }
}
pub fn cloaked(hwnd: HWND) -> bool {
    unsafe {
        let mut value = 0u32;
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as _, (&mut value as *mut u32).cast(), 4);
        value != 0
    }
}
pub fn process(hwnd: HWND) -> (String, bool, bool) {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let h = Owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid));
        if h.0.is_null() {
            return (String::new(), false, GetLastError() == ERROR_ACCESS_DENIED);
        }
        let mut path = [0; 1024];
        let mut n = 1024;
        let name = if QueryFullProcessImageNameW(h.0, 0, path.as_mut_ptr(), &mut n) != 0 {
            String::from_utf16_lossy(&path[..n as usize])
                .rsplit('\\')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
        } else {
            String::new()
        };
        let (elevated, access) = token(h.0);
        (name, elevated || access, false)
    }
}
pub const HOST: *const u16 = w!("CursorBallHostWindowClass");
pub const OVERLAY: *const u16 = w!("CursorBallOverlayClass");
pub const OPEN: u32 = WM_APP + 23;
pub const LIFT: u32 = WM_APP + 21;
pub const REBUILD: u32 = WM_APP + 30;
pub const COMMAND: u32 = WM_APP + 31;
pub const TRAY: u32 = WM_APP + 33;
pub const FATAL: u32 = WM_APP + 34;
pub const QUIT: usize = 999;

unsafe extern "system" fn wnd(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        match msg {
            WM_NCHITTEST if class(hwnd) == "CursorBallOverlayClass" => return HTTRANSPARENT as _,
            WM_MOUSEACTIVATE if class(hwnd) == "CursorBallOverlayClass" => {
                return MA_NOACTIVATE as _;
            }
            WM_CLOSE => {
                PostThreadMessageW(GetCurrentThreadId(), COMMAND, QUIT, 0);
                return 0;
            }
            WM_ENDSESSION if w != 0 => {
                PostQuitMessage(0);
                return 0;
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE
                if msg != WM_SETTINGCHANGE || w == SPI_SETWORKAREA as usize =>
            {
                PostThreadMessageW(GetCurrentThreadId(), REBUILD, 0, 0);
            }
            WM_COMMAND | WM_HOTKEY | TRAY | OPEN | LIFT | FATAL => {
                let event = match msg {
                    WM_COMMAND | WM_HOTKEY => COMMAND,
                    _ => msg,
                };
                PostThreadMessageW(GetCurrentThreadId(), event, w, l);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}
pub fn register() -> std::io::Result<()> {
    unsafe {
        for cls in [HOST, OVERLAY] {
            let windows = WNDCLASSW {
                lpfnWndProc: Some(wnd),
                hInstance: instance(),
                lpszClassName: cls,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hIcon: application_icon(false),
                hbrBackground: null_mut(),
                ..Default::default()
            };
            if RegisterClassW(&windows) == 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(())
    }
}
unsafe extern "system" fn monitor(mon: HMONITOR, _: HDC, _: *mut RECT, data: isize) -> i32 {
    unsafe {
        let list = &mut *(data as *mut Vec<Screen>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as _;
        if GetMonitorInfoW(mon, &mut info.monitorInfo) == 0 {
            return 1;
        }
        let mut rect = info.monitorInfo.rcMonitor;
        let mut dm = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as _,
            ..Default::default()
        };
        let hz = if EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm)
            != 0
            && dm.dmDisplayFrequency >= 30
        {
            dm.dmDisplayFrequency as f64
        } else {
            60.0
        };
        let mut dpi = 96;
        let mut y = 96;
        GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi, &mut y);
        let mut bar = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as _,
            ..Default::default()
        };
        let edge = if SHAppBarMessage(ABM_GETSTATE, &mut bar) & ABS_AUTOHIDE as usize != 0
            && SHAppBarMessage(ABM_GETTASKBARPOS, &mut bar) != 0
            && MonitorFromRect(&bar.rc, MONITOR_DEFAULTTONEAREST) == mon
        {
            bar.uEdge
        } else {
            ABE_BOTTOM
        };
        match edge {
            ABE_TOP => rect.top += 1,
            ABE_LEFT => rect.left += 1,
            ABE_RIGHT => rect.right -= 1,
            _ => rect.bottom -= 1,
        }
        let (x, y, w, h) = (
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        );
        let ex = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE;
        let mut hwnd = null_mut();
        if token(GetCurrentProcess()).1 {
            type Create = unsafe extern "system" fn(
                u32,
                *const u16,
                *const u16,
                u32,
                i32,
                i32,
                i32,
                i32,
                HWND,
                HMENU,
                HINSTANCE,
                *const std::ffi::c_void,
                u32,
            ) -> HWND;
            if let Some(p) = GetProcAddress(
                GetModuleHandleW(w!("user32.dll")),
                c"CreateWindowInBand".as_ptr().cast(),
            ) {
                let create: Create = std::mem::transmute(p);
                hwnd = create(
                    ex,
                    OVERLAY,
                    w!("CursorBallOverlay"),
                    WS_POPUP,
                    x,
                    y,
                    w,
                    h,
                    null_mut(),
                    null_mut(),
                    instance(),
                    null(),
                    2,
                );
            }
        }
        if hwnd.is_null() {
            hwnd = CreateWindowExW(
                ex,
                OVERLAY,
                w!("CursorBallOverlay"),
                WS_POPUP,
                x,
                y,
                w,
                h,
                null_mut(),
                null_mut(),
                instance(),
                null(),
            );
        }
        if hwnd.is_null() {
            return 1;
        }
        SetPropW(hwnd, w!("NonRudeHWND"), 1usize as _);
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_EXCLUDED_FROM_PEEK as _,
            (&1i32 as *const i32).cast(),
            4,
        );
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
        );
        list.push(Screen {
            hwnd: hwnd as _,
            viewport: [x as _, y as _, w as _, h as _],
            dpi: dpi as f32 / 96.0,
            hz,
        });
        1
    }
}
pub fn screens() -> Vec<Screen> {
    let mut list = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(monitor),
            (&mut list as *mut Vec<Screen>) as _,
        );
    }
    list
}
pub fn destroy(list: &[Screen]) {
    for s in list {
        unsafe {
            DestroyWindow(s.hwnd as _);
        }
    }
}
