use crate::{config::Config, guard, integration, ui::*, win::*, worker::Worker};
use std::{fs, io, path::PathBuf, process::Command, time::SystemTime};
use windows_sys::Win32::UI::Input::*;

fn hotkey(s: &str) -> Option<(u32, u32)> {
    let mut mods = MOD_NOREPEAT;
    let mut key = None;
    for token in s.split('+') {
        let t = token.trim().to_ascii_lowercase();
        match t.as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "meta" | "super" => mods |= MOD_WIN,
            _ if key.is_some() => return None,
            _ if t.len() == 1 && t.as_bytes()[0].is_ascii_alphanumeric() => {
                key = Some(t.as_bytes()[0].to_ascii_uppercase() as u32)
            }
            _ => {
                let n = t.strip_prefix('f')?.parse::<u32>().ok()?;
                if !(1..=24).contains(&n) {
                    return None;
                }
                key = Some(VK_F1 as u32 + n - 1);
            }
        }
    }
    Some((mods, key?))
}
struct App {
    host: HWND,
    path: PathBuf,
    stamp: Option<SystemTime>,
    config: Config,
    active: bool,
    auto: bool,
    installed: bool,
    worker: Option<Worker>,
    guardian: guard::Guardian,
}
impl Drop for App {
    fn drop(&mut self) {
        self.worker.take();
        tray(self.host, false, false);
        unsafe {
            UnregisterHotKey(self.host, TOGGLE as _);
            UnregisterHotKey(self.host, PANEL as _);
            DestroyWindow(self.host);
        }
    }
}
impl App {
    fn edit_config(&self) -> io::Result<()> {
        if !self.path.exists() {
            fs::write(&self.path, include_str!("../config.toml"))?;
        }
        Command::new("notepad.exe").arg(&self.path).spawn()?;
        Ok(())
    }
    fn apply(&mut self, policies: bool) {
        if policies {
            unsafe {
                for (id, spec) in [
                    (TOGGLE, &self.config.hotkeys.toggle),
                    (PANEL, &self.config.hotkeys.settings),
                ] {
                    UnregisterHotKey(self.host, id as _);
                    if self.config.hotkeys.enabled
                        && let Some((mods, key)) = hotkey(spec)
                    {
                        RegisterHotKey(self.host, id as _, mods, key);
                    }
                }
            }
            tray(self.host, !self.config.behavior.hide_tray_icon, self.active);
        }
        if let Some(w) = &self.worker {
            w.apply(&self.config, self.active);
        }
    }
    fn tick(&mut self) -> io::Result<()> {
        if self.guardian.exited()? {
            return Err(io::Error::other("守卫进程已停止，已退出并恢复系统光标"));
        }
        let stamp = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if stamp.is_some()
            && stamp != self.stamp
            && let Ok(c) = Config::load(&self.path)
        {
            self.config = c;
            self.stamp = stamp;
            self.apply(true);
        }
        Ok(())
    }
    fn command(&mut self, id: usize) -> io::Result<()> {
        match id {
            PANEL => self.edit_config()?,
            TOGGLE => {
                self.active = !self.active;
                self.apply(true);
            }
            AUTOSTART => {
                let exe = std::env::current_exe()?;
                integration::set_startup((!self.auto).then_some(exe.as_path()))?;
                self.auto = !self.auto;
            }
            ACCESS => integration::request(self.host)?,
            _ => {}
        }
        Ok(())
    }
    fn pump(&mut self, open: bool) -> io::Result<()> {
        self.apply(true);
        if open {
            self.edit_config()?;
        }
        unsafe {
            let taskbar = RegisterWindowMessageW(w!("TaskbarCreated"));
            SetTimer(self.host, 1, 500, None);
            let mut msg = MSG::default();
            loop {
                match GetMessageW(&mut msg, null_mut(), 0, 0) {
                    0 => return Ok(()),
                    -1 => return Err(io::Error::last_os_error()),
                    _ => {}
                }
                if msg.message == WM_INPUT
                    && let Some(worker) = &self.worker
                {
                    worker.input(msg.lParam);
                }
                if msg.message == taskbar {
                    tray(self.host, !self.config.behavior.hide_tray_icon, self.active);
                }
                if msg.message == WM_TIMER && msg.hwnd == self.host {
                    match msg.wParam {
                        1 => self.tick()?,
                        2 => {
                            KillTimer(self.host, 2);
                            self.worker.take();
                            self.worker = Some(Worker::new(self.host, &self.config, self.active)?);
                        }
                        _ => {}
                    }
                    continue;
                }
                if msg.hwnd.is_null() {
                    let mut cmd = 0;
                    match msg.message {
                        OPEN => cmd = PANEL,
                        COMMAND if msg.wParam >> 16 == 0 => cmd = msg.wParam & 0xffff,
                        TRAY => match msg.lParam as u32 {
                            WM_LBUTTONDBLCLK => cmd = PANEL,
                            WM_RBUTTONUP | WM_CONTEXTMENU => {
                                if let Some(w) = &self.worker {
                                    w.apply(&self.config, false);
                                }
                                cmd = menu(self.host, self.active, self.auto, self.installed);
                                if let Some(w) = &self.worker {
                                    w.apply(&self.config, self.active);
                                }
                            }
                            _ => {}
                        },
                        LIFT => {
                            if let Some(worker) = &self.worker {
                                for s in &worker.screens {
                                    SetWindowPos(
                                        s.hwnd as _,
                                        HWND_TOPMOST,
                                        0,
                                        0,
                                        0,
                                        0,
                                        SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
                                    );
                                }
                            }
                        }
                        REBUILD => {
                            SetTimer(self.host, 2, 350, None);
                        }
                        FATAL => return Err(io::Error::other("无法初始化或恢复 Direct3D 叠层")),
                        _ => {}
                    }
                    if cmd == QUIT {
                        return Ok(());
                    }
                    if cmd != 0
                        && let Err(e) = self.command(cmd)
                    {
                        message("CursorBall", &e.to_string(), MB_ICONERROR);
                    }
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
pub fn run(path: PathBuf, open: bool) -> io::Result<()> {
    unsafe {
        let singleton = Owned(CreateMutexW(
            null(),
            0,
            w!("Local\\CursorBall_SingleInstance_Mutex"),
        ));
        if singleton.0.is_null() {
            return Err(io::Error::last_os_error());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let existing = FindWindowW(HOST, null());
            if !existing.is_null() {
                PostMessageW(existing, OPEN, 0, 0);
            }
            return Ok(());
        }
        let config = Config::open(&path)?;
        let stamp = fs::metadata(&path).and_then(|m| m.modified()).ok();
        let mut power = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED
                | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
            StateMask: 0,
        };
        if SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            (&power as *const PROCESS_POWER_THROTTLING_STATE).cast(),
            size_of_val(&power) as _,
        ) == 0
        {
            power.ControlMask = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
            SetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                (&power as *const PROCESS_POWER_THROTTLING_STATE).cast(),
                size_of_val(&power) as _,
            );
        }
        register()?;
        let host = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            HOST,
            w!("CursorBall"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance(),
            null(),
        );
        if host.is_null() {
            return Err(io::Error::last_os_error());
        }
        let device = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: host,
        };
        if RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as _) == 0 {
            return Err(io::Error::last_os_error());
        }
        let guardian = guard::start_guardian()?;
        let worker = Worker::new(host, &config, true)?;
        let mut app = App {
            host,
            path,
            stamp,
            config,
            active: true,
            auto: integration::startup().is_some(),
            installed: integration::installed(),
            worker: Some(worker),
            guardian,
        };
        app.pump(open)
    }
}
#[test]
fn parse_shortcuts() {
    assert_eq!(
        hotkey("Ctrl + Alt + m"),
        Some((MOD_NOREPEAT | MOD_CONTROL | MOD_ALT, 77))
    );
    assert_eq!(
        hotkey("Win+Shift+F24"),
        Some((MOD_NOREPEAT | MOD_WIN | MOD_SHIFT, VK_F24 as u32))
    );
    for bad in ["none", "Alt", "F25", "Ctrl+A+Z", "Alt+unknown"] {
        assert_eq!(hotkey(bad), None);
    }
}
