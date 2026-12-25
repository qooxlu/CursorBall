use crate::{config::Config, grab, motion::Shape, preview::SHAPES, win::*};
use std::{
    os::windows::{ffi::OsStrExt, io::AsRawHandle, process::CommandExt},
    process::{Child, Command},
    time::{Duration, Instant},
};
use windows_sys::Win32::{System::Threading::CREATE_NEW_PROCESS_GROUP, UI::Magnification::*};

pub fn reset() -> bool {
    unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), 0) != 0 }
}

pub enum Guardian {
    Portable(Child),
    UiAccess(Owned),
}
impl Guardian {
    fn handle(&self) -> HANDLE {
        match self {
            Self::Portable(child) => child.as_raw_handle(),
            Self::UiAccess(process) => process.0,
        }
    }

    pub fn exited(&self) -> std::io::Result<bool> {
        match unsafe { WaitForSingleObject(self.handle(), 0) } {
            WAIT_TIMEOUT => Ok(false),
            WAIT_OBJECT_0 => Ok(true),
            _ => Err(std::io::Error::last_os_error()),
        }
    }
}

// Wait until the helper holds a live process handle before changing any cursor.
pub fn start_guardian() -> std::io::Result<Guardian> {
    unsafe {
        let pid = std::process::id();
        let name = wide(&format!("Local\\CursorBall.Ready.{pid}"));
        let event = Owned(CreateEventW(null(), 1, 0, name.as_ptr()));
        if event.0.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let exe = std::env::current_exe()?;
        let child = if token(GetCurrentProcess()).1 {
            // The installed executable also declares UIAccess in guardian mode.
            // Let the Windows shell launch it under the signed manifest.
            let file: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
            let args = wide(&format!("--cursor-guardian {pid}"));
            let mut launch = SHELLEXECUTEINFOW {
                cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
                lpVerb: w!("open"),
                lpFile: file.as_ptr(),
                lpParameters: args.as_ptr(),
                nShow: SW_HIDE,
                ..Default::default()
            };
            if ShellExecuteExW(&mut launch) == 0 {
                return Err(std::io::Error::other(format!(
                    "无法启动 UIAccess 光标守卫：{}",
                    std::io::Error::last_os_error()
                )));
            }
            if launch.hProcess.is_null() {
                return Err(std::io::Error::other("未获得 UIAccess 光标守卫的进程句柄"));
            }
            Guardian::UiAccess(Owned(launch.hProcess))
        } else {
            Guardian::Portable(
                Command::new(exe)
                    .args(["--cursor-guardian", &pid.to_string()])
                    .creation_flags(CREATE_NEW_PROCESS_GROUP)
                    .spawn()?,
            )
        };
        let handles = [event.0, child.handle()];
        match WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, 5000) {
            WAIT_OBJECT_0 => Ok(child),
            WAIT_TIMEOUT => Err(std::io::Error::other("光标守卫启动超时")),
            status if status == WAIT_OBJECT_0 + 1 => {
                Err(std::io::Error::other("光标守卫在初始化完成前退出"))
            }
            _ => Err(std::io::Error::last_os_error()),
        }
    }
}
pub fn guardian(pid: u32) {
    unsafe {
        let parent = Owned(OpenProcess(PROCESS_SYNCHRONIZE, 0, pid));
        if parent.0.is_null() {
            return;
        }
        let ready = Owned(OpenEventW(
            EVENT_MODIFY_STATE,
            0,
            wide(&format!("Local\\CursorBall.Ready.{pid}")).as_ptr(),
        ));
        if ready.0.is_null() || SetEvent(ready.0) == 0 {
            return;
        }
        if WaitForSingleObject(parent.0, INFINITE) == WAIT_OBJECT_0 {
            reset();
        }
    }
}
fn fullscreen(hwnd: HWND, name: &str) -> bool {
    if [
        // Shell surfaces can span a monitor without being exclusive fullscreen apps.
        "startmenuexperiencehost.exe",
        "shellexperiencehost.exe",
        "shellhost.exe",
        "searchhost.exe",
        "searchapp.exe",
        "textinputhost.exe",
        "chrome.exe",
        "msedge.exe",
        "firefox.exe",
        "brave.exe",
        "chromium.exe",
        "vivaldi.exe",
        "opera.exe",
        "arc.exe",
        "zen.exe",
        "waterfox.exe",
        "360se.exe",
        "360chrome.exe",
        "360chromex.exe",
        "qqbrowser.exe",
        "sogouexplorer.exe",
        "maxthon.exe",
        "floorp.exe",
    ]
    .contains(&name)
    {
        return false;
    }
    unsafe {
        if hwnd.is_null()
            || IsWindowVisible(hwnd) == 0
            || IsIconic(hwnd) != 0
            || GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION != 0
            || matches!(
                class(hwnd).as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            )
            || cloaked(hwnd)
        {
            return false;
        }
        let mut r = RECT::default();
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        if GetWindowRect(hwnd, &mut r) == 0
            || GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) == 0
        {
            return false;
        }
        let b = info.rcMonitor;
        r.left <= b.left + 1
            && r.top <= b.top + 1
            && r.right >= b.right - 1
            && r.bottom >= b.bottom - 1
    }
}
fn task_switcher(hwnd: HWND) -> bool {
    matches!(
        class(hwnd).as_str(),
        "MultitaskingViewFrame"
            | "TaskSwitcherWnd"
            | "TaskSwitcherOverlayWnd"
            | "ForegroundStaging"
            | "XamlExplorerHostIslandWindow"
    )
}
fn band(hwnd: HWND) -> u32 {
    type Band = unsafe extern "system" fn(HWND, *mut u32) -> i32;
    unsafe {
        let mut value = 0;
        if let Some(p) = GetProcAddress(
            GetModuleHandleW(w!("user32.dll")),
            c"GetWindowBand".as_ptr().cast(),
        ) {
            let query: Band = std::mem::transmute(p);
            query(hwnd, &mut value);
        }
        value
    }
}
fn blocked(hwnd: HWND, own: u32) -> bool {
    let target = band(hwnd);
    if target != 0
        && target != own
        && target != 12
        && if own == 2 {
            matches!(target, 14 | 15 | 17..)
        } else {
            target > own
        }
    {
        return true;
    }
    let (name, high, denied) = process(hwnd);
    let top = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 };
    let (admin, access) = token(unsafe { GetCurrentProcess() });
    denied
        || (top && high && !admin && !access)
        || matches!(
            name.as_str(),
            "lockapp.exe"
                | "credentialuibroker.exe"
                | "consentui.exe"
                | "smartscreen.exe"
                | "useraccountbroker.exe"
        )
}
const SLOTS: [*const u16; 11] = [
    IDC_ARROW,
    IDC_HAND,
    IDC_IBEAM,
    IDC_SIZEWE,
    IDC_SIZENS,
    IDC_SIZENWSE,
    IDC_SIZENESW,
    IDC_CROSS,
    IDC_SIZEALL,
    IDC_APPSTARTING,
    IDC_WAIT,
];
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Suspend,
    Trail,
    Custom(Shape),
}
pub struct Guard {
    hidden: bool,
    mag: bool,
    grab_hidden: bool,
    saved: [HCURSOR; 11],
    shared: [HCURSOR; 11],
    fg: HWND,
    fg_at: Instant,
    paused: bool,
    hit: HWND,
    hit_blocked: bool,
    hit_at: Instant,
    raise: Instant,
    last_grab: HCURSOR,
    grab_at: Instant,
    grip: Option<Shape>,
}
impl Guard {
    pub fn new() -> Self {
        let old = Instant::now() - Duration::from_secs(3);
        let shared = SLOTS.map(|id| unsafe { LoadCursorW(null_mut(), id) });
        let saved = shared.map(|h| unsafe { CopyIcon(h) });
        Self {
            hidden: false,
            mag: false,
            grab_hidden: false,
            saved,
            shared,
            fg: null_mut(),
            fg_at: old,
            paused: false,
            hit: null_mut(),
            hit_blocked: false,
            hit_at: old,
            raise: old,
            last_grab: null_mut(),
            grab_at: old,
            grip: None,
        }
    }
    fn show_grab(&mut self) {
        if self.grab_hidden && unsafe { MagShowSystemCursor(1) } != 0 {
            self.grab_hidden = false;
        }
    }
    fn hide(&mut self) -> bool {
        if self.hidden {
            return true;
        }
        if self.saved.iter().any(|h| h.is_null()) {
            return false;
        }
        unsafe {
            for (i, id) in SLOTS.iter().enumerate() {
                let h = CreateCursor(
                    instance(),
                    i as _,
                    0,
                    32,
                    32,
                    [255u8; 128].as_ptr().cast(),
                    [0u8; 128].as_ptr().cast(),
                );
                if h.is_null() || SetSystemCursor(h, *id as u32) == 0 {
                    if !h.is_null() {
                        DestroyCursor(h);
                    }
                    self.restore();
                    return false;
                }
                self.hidden = true;
                self.shared[i] = LoadCursorW(null_mut(), *id);
            }
            true
        }
    }
    pub fn restore(&mut self) {
        self.show_grab();
        if !self.hidden {
            return;
        }
        unsafe {
            let mut ok = true;
            for (i, id) in SLOTS.iter().enumerate() {
                let h = CopyIcon(self.saved[i]);
                if h.is_null() || SetSystemCursor(h, *id as u32) == 0 {
                    ok = false;
                    if !h.is_null() {
                        DestroyCursor(h);
                    }
                }
            }
            self.hidden = !(ok || reset());
            self.shared = SLOTS.map(|id| LoadCursorW(null_mut(), id));
        }
    }
    fn obscured(&mut self, host: HWND, overlay: HWND, p: POINT) -> bool {
        unsafe {
            if IsWindowVisible(overlay) == 0 || IsIconic(overlay) != 0 || cloaked(overlay) {
                return true;
            }
            let hit = WindowFromPoint(p);
            if hit != self.hit || self.hit_at.elapsed().as_millis() > 250 {
                let root = GetAncestor(hit, GA_ROOT);
                let own = band(overlay).max(1);
                self.hit_blocked = !hit.is_null()
                    && (blocked(hit, own)
                        || (!root.is_null() && root != hit && blocked(root, own)));
                self.hit = hit;
                self.hit_at = Instant::now();
            }
            if self.hit_blocked || (!hit.is_null() && IsHungAppWindow(hit) != 0) {
                return true;
            }
            let mut win = overlay;
            for _ in 0..256 {
                win = GetWindow(win, GW_HWNDPREV);
                if win.is_null() {
                    break;
                }
                let mut r = RECT::default();
                if IsWindowVisible(win) == 0
                    || IsIconic(win) != 0
                    || GetWindowRect(win, &mut r) == 0
                    || PtInRect(&r, p) == 0
                    || r.right - r.left <= 2
                    || r.bottom - r.top <= 2
                {
                    continue;
                }
                let cls = class(win);
                let ex = GetWindowLongW(win, GWL_EXSTYLE) as u32;
                if matches!(
                    cls.as_str(),
                    "CursorBallOverlayClass"
                        | "tooltips_class32"
                        | "SysShadow"
                        // Windows Task View and the Alt+Tab window switcher
                        // are shell surfaces that should not suspend our
                        // cursor overlay while they cover the desktop.
                        | "MultitaskingViewFrame"
                        | "TaskSwitcherWnd"
                        | "TaskSwitcherOverlayWnd"
                        | "ForegroundStaging"
                        | "XamlExplorerHostIslandWindow"
                ) || cloaked(win)
                    || (cls != "TaskListThumbnailWnd"
                        && ex & WS_EX_LAYERED != 0
                        && ex & WS_EX_TRANSPARENT != 0)
                {
                    continue;
                }
                if matches!(cls.as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
                    && (r.right - r.left <= 4 || r.bottom - r.top <= 4)
                {
                    continue;
                }
                if self.raise.elapsed().as_millis() > 1500 && !blocked(win, band(overlay).max(1)) {
                    PostMessageW(host, LIFT, 0, 0);
                    self.raise = Instant::now();
                }
                return true;
            }
            false
        }
    }
    pub fn update(
        &mut self,
        host: HWND,
        overlay: HWND,
        p: POINT,
        c: &Config,
        enabled: bool,
    ) -> Mode {
        unsafe {
            if !enabled || overlay.is_null() {
                self.restore();
                return Mode::Suspend;
            }
            let fg = GetForegroundWindow();
            if self.fg != fg || self.fg_at.elapsed().as_millis() >= 250 {
                self.fg = fg;
                self.fg_at = Instant::now();
                let name = process(fg).0;
                self.paused = (c.behavior.pause_in_fullscreen
                    && !task_switcher(fg)
                    && fullscreen(fg, &name))
                    || c.behavior
                        .disabled_processes
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case(&name));
            }
            let mut info = CURSORINFO {
                cbSize: size_of::<CURSORINFO>() as _,
                ..Default::default()
            };
            if self.paused
                || GetCursorInfo(&mut info) == 0
                || info.flags & CURSOR_SHOWING == 0
                || self.obscured(host, overlay, p)
            {
                self.restore();
                return Mode::Suspend;
            }
            let h = info.hCursor;
            let index = self.shared.iter().position(|&v| v == h);
            if !self.hide() {
                return Mode::Trail;
            }
            if let Some(i) = index.or_else(|| self.shared.iter().position(|&v| v == h)) {
                self.show_grab();
                return Mode::Custom(SHAPES[i]);
            }
            if self.last_grab != h || self.grab_at.elapsed().as_secs() >= 1 {
                self.last_grab = h;
                self.grab_at = Instant::now();
                self.grip = grab::detect(h);
            }
            if let Some(shape) = self.grip {
                if !self.mag {
                    self.mag = MagInitialize() != 0;
                }
                if self.mag && (self.grab_hidden || MagShowSystemCursor(0) != 0) {
                    self.grab_hidden = true;
                    let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
                        VK_RBUTTON
                    } else {
                        VK_LBUTTON
                    };
                    return Mode::Custom(if GetAsyncKeyState(key as _) < 0 {
                        Shape::Grabbing
                    } else {
                        shape
                    });
                }
            }
            self.show_grab();
            Mode::Trail
        }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        self.restore();
        unsafe {
            if self.mag {
                MagUninitialize();
            }
            for h in self.saved {
                if !h.is_null() {
                    DestroyCursor(h);
                }
            }
        }
    }
}
