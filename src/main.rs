#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod config;
mod grab;
mod guard;
mod integration;
mod motion;
mod preview;
mod renderer;
mod ui;
mod win;
mod worker;

use std::{env, io, path::Path};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let path = env::current_exe()?.with_file_name(config::FILE_NAME);
    let mut open = false;
    let mut offline = false;
    let mut portable = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--cursor-guardian") => {
                let pid = args
                    .next()
                    .and_then(|s| s.to_str()?.parse().ok())
                    .ok_or_else(|| io::Error::other("缺少进程 ID"))?;
                guard::guardian(pid);
                return Ok(());
            }
            Some("--install-uiaccess" | "--install-uiaccess-only" | "--uninstall-uiaccess") => {
                return Ok(integration::install(
                    arg == "--uninstall-uiaccess",
                    arg == "--install-uiaccess",
                )?);
            }
            Some("--portable") => portable = true,
            Some("--settings") => open = true,
            Some("--render-preview" | "--render-shapes") => {
                let out = args
                    .next()
                    .ok_or_else(|| io::Error::other("缺少 PNG 输出路径"))?;
                let cfg = config::Config::open(&path)?;
                preview::render(
                    &renderer::Gpu::new()?,
                    &cfg,
                    arg == "--render-shapes",
                    Path::new(&out),
                )?;
                offline = true;
            }
            _ => return Err(io::Error::other("未知参数").into()),
        }
    }
    if !offline && (portable || !integration::start_with_coverage(open)?) {
        app::run(integration::settings_path(path)?, open)?;
    }
    Ok(())
}
fn main() {
    use windows_sys::Win32::System::Com::*;
    unsafe {
        win::SetProcessDpiAwarenessContext(win::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let com = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as _) };
    let result = run();
    if com >= 0 {
        unsafe {
            CoUninitialize();
        }
    }
    if let Err(e) = result {
        if !env::args_os().any(|arg| {
            arg == "--render-preview" || arg == "--render-shapes" || arg == "--cursor-guardian"
        }) {
            win::message("CursorBall", &e.to_string(), win::MB_ICONERROR);
        }
        eprintln!("{e}");
        std::process::exit(1);
    }
}
