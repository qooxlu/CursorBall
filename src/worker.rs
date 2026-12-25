use crate::{
    config::Config,
    guard::{Guard, Mode},
    motion::{Motion, Point, Shape},
    renderer::{Renderer, Screen},
    win::*,
};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Media::{timeBeginPeriod, timeEndPeriod},
    System::Com::*,
    UI::Input::*,
};
struct Input {
    position: Point,
    time: f64,
    flags: u32,
}
struct State {
    pending: VecDeque<Input>,
    settings: Option<(Config, bool)>,
    stop: bool,
}
pub struct Worker {
    pub screens: Vec<Screen>,
    state: Arc<Mutex<State>>,
    start: Instant,
    thread: Option<JoinHandle<()>>,
}
impl Worker {
    pub fn new(host: HWND, config: &Config, enabled: bool) -> std::io::Result<Self> {
        let screens = screens();
        if screens.is_empty() {
            return Err(std::io::Error::other("无法创建显示器叠层"));
        }
        let state = Arc::new(Mutex::new(State {
            pending: VecDeque::new(),
            settings: None,
            stop: false,
        }));
        let start = Instant::now();
        let mut worker = Self {
            screens,
            state,
            start,
            thread: None,
        };
        worker.apply(config, enabled);
        let shared = worker.state.clone();
        let displays = worker.screens.clone();
        let host = host as usize;
        worker.thread = Some(thread::Builder::new().name("D3D11".into()).spawn(move || {
            let ok = std::panic::catch_unwind(|| run(host as _, &displays, start, &shared))
                .unwrap_or(false);
            if !ok {
                unsafe {
                    PostMessageW(host as _, FATAL, 0, 0);
                }
            }
        })?);
        Ok(worker)
    }
    pub fn apply(&self, c: &Config, enabled: bool) {
        for screen in &self.screens {
            unsafe {
                SetWindowDisplayAffinity(
                    screen.hwnd as _,
                    if c.behavior.exclude_from_capture {
                        WDA_EXCLUDEFROMCAPTURE
                    } else {
                        WDA_NONE
                    },
                );
            }
        }
        self.state.lock().unwrap().settings = Some((c.clone(), enabled));
        self.wake();
    }
    fn wake(&self) {
        if let Some(t) = &self.thread {
            t.thread().unpark();
        }
    }
    pub fn input(&self, raw: isize) {
        unsafe {
            let mut data = RAWINPUT::default();
            let mut len = size_of::<RAWINPUT>() as u32;
            if GetRawInputData(
                raw as _,
                RID_INPUT,
                (&mut data as *mut RAWINPUT).cast(),
                &mut len,
                size_of::<RAWINPUTHEADER>() as _,
            ) != len
                || data.header.dwType != RIM_TYPEMOUSE
            {
                return;
            }
            let mut p = POINT::default();
            if GetCursorPos(&mut p) == 0 {
                return;
            }
            let m = data.data.mouse;
            let flags = m.Anonymous.Anonymous.usButtonFlags as u32;
            let mut state = self.state.lock().unwrap();
            if state.pending.len() >= 256 {
                state.pending.pop_front();
            }
            state.pending.push_back(Input {
                position: Point(p.x as _, p.y as _),
                time: self.start.elapsed().as_secs_f64(),
                flags,
            });
            drop(state);
            self.wake();
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).stop = true;
        self.wake();
        if let Some(t) = self.thread.take() {
            // DXGI may send synchronous window messages during teardown.
            while !t.is_finished() {
                unsafe {
                    let mut msg = MSG::default();
                    PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
                }
                thread::sleep(Duration::from_millis(1));
            }
            let _ = t.join();
        }
        destroy(&self.screens);
    }
}
struct Clock {
    timer: Owned,
    com: bool,
}
impl Clock {
    fn new() -> Self {
        unsafe {
            let com = CoInitializeEx(null_mut(), COINIT_MULTITHREADED as _) >= 0;
            timeBeginPeriod(1);
            let mut h = CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            );
            if h.is_null() {
                h = CreateWaitableTimerW(null(), 0, null());
            }
            Self {
                timer: Owned(h),
                com,
            }
        }
    }
    fn wait(&self, seconds: f64) {
        if seconds < 0.0004 {
            return;
        }
        unsafe {
            let due = -(seconds * 1e7) as i64;
            if !self.timer.0.is_null()
                && SetWaitableTimer(self.timer.0, &due, 0, None, null(), 0) != 0
            {
                WaitForSingleObject(self.timer.0, 100);
            } else {
                thread::sleep(Duration::from_secs_f64(seconds));
            }
        }
    }
}
impl Drop for Clock {
    fn drop(&mut self) {
        unsafe {
            timeEndPeriod(1);
            if self.com {
                CoUninitialize();
            }
        }
    }
}
fn run(host: HWND, screens: &[Screen], start: Instant, state: &Mutex<State>) -> bool {
    let clock = Clock::new();
    let mut config = Config::default();
    let mut enabled = false;
    let mut pending = VecDeque::new();
    let mut retries = 0;
    'recover: loop {
        let mut renderer = match Renderer::new(screens) {
            Ok(r) => r,
            Err(_) => return false,
        };
        let mut guard = Guard::new();
        let mut motion = Motion::new(Point::default(), 0.0, Shape::Arrow);
        let mut prev = Mode::Suspend;
        let mut last = Point::default();
        let mut dirty = true;
        let mut deadline = start.elapsed().as_secs_f64();
        loop {
            {
                let mut shared = state.lock().unwrap();
                if shared.stop {
                    return true;
                }
                if let Some((c, e)) = shared.settings.take() {
                    config = c;
                    enabled = e;
                    dirty = true;
                }
                std::mem::swap(&mut pending, &mut shared.pending);
            }
            let mut p = POINT::default();
            let valid = unsafe { GetCursorPos(&mut p) != 0 };
            let now = start.elapsed().as_secs_f64();
            let pos = Point(p.x as _, p.y as _);
            let display = screens.iter().find(|s| {
                let [x, y, w, h] = s.viewport;
                pos.0 >= x && pos.1 >= y && pos.0 < x + w && pos.1 < y + h
            });
            let mode = guard.update(
                host,
                display.map_or(null_mut(), |s| s.hwnd as _),
                p,
                &config,
                enabled && valid,
            );
            let (show, shape) = match mode {
                Mode::Custom(shape) => (true, shape),
                _ => (false, Shape::Arrow),
            };
            if mode != prev {
                dirty = true;
                if mode == Mode::Suspend || prev == Mode::Suspend {
                    motion = Motion::new(pos, now, shape);
                    last = pos;
                    pending.clear();
                }
                prev = mode;
            }
            let display = display.unwrap_or(&screens[0]);
            let mut idle = true;
            let suspended_input = mode == Mode::Suspend && !pending.is_empty();
            let result = if mode == Mode::Suspend {
                pending.clear();
                if dirty {
                    renderer.render(None, &config, false, true)
                } else {
                    Ok(true)
                }
            } else {
                dirty |= !pending.is_empty() || pos != last;
                for input in pending.drain(..) {
                    motion.sample(input.position, input.time);
                    if input.flags & (RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN) != 0 {
                        motion.button(true, input.position, input.time);
                    }
                    if input.flags & (RI_MOUSE_LEFT_BUTTON_UP | RI_MOUSE_RIGHT_BUTTON_UP) != 0 {
                        motion.button(false, input.position, input.time);
                    }
                }
                motion.sample(pos, now);
                last = pos;
                let frame = motion.step(now, display.dpi, &config, show, shape);
                idle = frame.idle;
                if !idle || dirty {
                    renderer.render(
                        Some(&frame),
                        &config,
                        show,
                        idle || dirty || frame.opacity <= 0.002,
                    )
                } else {
                    Ok(true)
                }
            };
            match result {
                Err(_) => {
                    guard.restore();
                    retries += 1;
                    if retries > 3 {
                        return false;
                    }
                    thread::sleep(Duration::from_millis(120));
                    continue 'recover;
                }
                Ok(false) => {
                    dirty = true;
                    clock.wait(0.002);
                    deadline = start.elapsed().as_secs_f64();
                    continue;
                }
                Ok(true) => {
                    dirty = false;
                    retries = 0;
                }
            }
            if suspended_input {
                clock.wait(0.014);
                deadline = start.elapsed().as_secs_f64();
            } else if idle {
                thread::park_timeout(Duration::from_millis(45));
                deadline = start.elapsed().as_secs_f64();
            } else {
                let interval = 1.0 / display.hz.max(30.0);
                let after = start.elapsed().as_secs_f64();
                if deadline < after - interval {
                    deadline = after;
                }
                deadline += interval;
                clock.wait(deadline - after);
            }
        }
    }
}
