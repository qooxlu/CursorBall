//! Windows startup settings and the UIAccess installation and launch flow.
use crate::{
    config::{Config, FILE_NAME},
    win::*,
};
use std::{
    fs, io,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
};
use windows_sys::Win32::System::Registry::*;

const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: *const u16 = w!("CursorBall");
pub fn startup() -> Option<String> {
    unsafe {
        let mut data = [0u16; 2048];
        let mut bytes = size_of_val(&data) as u32;
        if RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut bytes,
        ) != 0
        {
            return None;
        }
        Some(String::from_utf16_lossy(
            &data[..(bytes as usize / 2).saturating_sub(1)],
        ))
    }
}
pub fn set_startup(exe: Option<&Path>) -> io::Result<()> {
    unsafe {
        let status = if let Some(path) = exe {
            let data = wide(&format!("\"{}\"", path.display()));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as _,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        };
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status as _));
        }
        Ok(())
    }
}
fn powershell(script: &str) -> Command {
    let mut cmd = Command::new(
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
    );
    cmd.creation_flags(CREATE_NO_WINDOW).args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        script,
    ]);
    cmd
}
fn target() -> PathBuf {
    let mut dir = [0u16; 260];
    unsafe {
        if SHGetFolderPathW(
            null_mut(),
            CSIDL_PROGRAM_FILES as _,
            null_mut(),
            0,
            dir.as_mut_ptr(),
        ) < 0
        {
            return PathBuf::from(r"C:\Program Files\CursorBall\CursorBall.exe");
        }
    }
    PathBuf::from(String::from_utf16_lossy(
        &dir[..dir.iter().position(|&c| c == 0).unwrap_or(dir.len())],
    ))
    .join(r"CursorBall\CursorBall.exe")
}
pub fn installed() -> bool {
    target().is_file()
}
// Installed applications normally cannot write to Program Files. Import the
// existing configuration once and keep later edits in the user's profile.
pub fn settings_path(portable: PathBuf) -> io::Result<PathBuf> {
    if !portable
        .to_string_lossy()
        .eq_ignore_ascii_case(&target().with_file_name(FILE_NAME).to_string_lossy())
    {
        return Ok(portable);
    }
    let profile =
        std::env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("缺少 LOCALAPPDATA"))?;
    let dir = PathBuf::from(profile).join("CursorBall");
    fs::create_dir_all(&dir)?;
    let path = dir.join(FILE_NAME);
    seed(&portable, &path)?;
    Ok(path)
}
fn path_text(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

// Shell launch lets Windows load the signed application with its UIAccess
// token. Start it from the original user's process after the installer exits.
pub fn start_with_coverage(open_settings: bool) -> io::Result<bool> {
    if unsafe { token(GetCurrentProcess()) }.1 {
        return Ok(false);
    }
    let exe = target();
    let source = std::env::current_exe()?;
    if source
        .to_string_lossy()
        .eq_ignore_ascii_case(&exe.to_string_lossy())
    {
        return Err(io::Error::other(
            "Windows 未授予系统界面覆盖权限，请从构建产物重新安装",
        ));
    }
    let installed = exe.is_file();
    let newer_build = fs::metadata(&source)
        .and_then(|meta| meta.modified())
        .is_ok_and(|source_time| {
            fs::metadata(&exe)
                .and_then(|meta| meta.modified())
                .is_ok_and(|installed_time| source_time > installed_time)
        });
    if !installed || (!cfg!(debug_assertions) && newer_build) {
        let (title, detail) = if installed {
            (
                "更新系统界面覆盖版",
                "当前构建比已安装的 CursorBall 更新。是否通过管理员授权安装此构建？已有配置会保留。选择“否”可继续启动已安装的版本。",
            )
        } else {
            (
                "启用系统界面覆盖",
                "安装 CursorBall 后可覆盖开始菜单和快速设置。安装将请求管理员授权，在本机创建并信任代码签名证书，并将程序安装到 Program Files。选择“否”可使用便携模式。",
            )
        };
        if message(title, detail, MB_YESNO | MB_ICONINFORMATION) != IDYES {
            if installed {
                launch_installed(open_settings)?;
            }
            return Ok(installed);
        }
        let source = path_text(&source);
        let mut launch = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: source.as_ptr(),
            lpParameters: w!("--install-uiaccess-only"),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        unsafe {
            if ShellExecuteExW(&mut launch) == 0 {
                let err = io::Error::last_os_error();
                if err.raw_os_error() == Some(ERROR_CANCELLED as i32) {
                    return Ok(false);
                }
                return Err(err);
            }
            let installer = Owned(launch.hProcess);
            if installer.0.is_null() || WaitForSingleObject(installer.0, INFINITE) != WAIT_OBJECT_0
            {
                return Err(io::Error::other("无法读取系统覆盖安装结果"));
            }
            let mut status = 0;
            if GetExitCodeProcess(installer.0, &mut status) == 0 {
                return Err(io::Error::last_os_error());
            }
            if status != 0 {
                return Ok(false);
            }
        }
    }
    launch_installed(open_settings)?;
    Ok(true)
}

fn launch_installed(open_settings: bool) -> io::Result<()> {
    let exe = path_text(&target());
    let args = if open_settings {
        w!("--settings")
    } else {
        null()
    };
    if unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            exe.as_ptr(),
            args,
            null(),
            SW_SHOWNORMAL,
        )
    } as isize
        <= 32
    {
        return Err(io::Error::other("无法启动已安装的系统覆盖版"));
    }
    Ok(())
}

pub fn request(parent: HWND) -> io::Result<()> {
    let uninstall = installed();
    let text = if uninstall {
        "卸载系统覆盖版并移除本机 CursorBall 签名证书？配置文件会保留。"
    } else {
        "将 CursorBall 安装到 Program Files，并在本机创建、信任用于 UIAccess 的代码签名证书。是否继续？"
    };
    if message(
        "系统界面覆盖",
        text,
        MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
    ) != IDYES
    {
        return Ok(());
    }
    let mut exe = std::env::current_exe()?;
    if uninstall && exe == target() {
        let helper =
            std::env::temp_dir().join(format!("CursorBall-uninstall-{}.exe", std::process::id()));
        fs::copy(exe, &helper)?;
        // The uninstaller runs with normal UAC elevation and is launched from
        // a temporary directory, which is outside the secure UIAccess locations.
        let manifest =
            include_str!("uiaccess.manifest").replace("uiAccess=\"true\"", "uiAccess=\"false\"");
        embed_manifest(&helper, manifest.as_bytes())?;
        exe = helper;
    }
    let verb = if uninstall {
        w!("--uninstall-uiaccess")
    } else {
        w!("--install-uiaccess")
    };
    if unsafe {
        ShellExecuteW(
            parent,
            w!("runas"),
            path_text(&exe).as_ptr(),
            verb,
            null(),
            SW_SHOWNORMAL,
        )
    } as isize
        <= 32
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
fn embed_manifest(path: &Path, bytes: &[u8]) -> io::Result<()> {
    unsafe {
        let update = BeginUpdateResourceW(path_text(path).as_ptr(), 0);
        if update.is_null() {
            return Err(io::Error::last_os_error());
        }
        let ok = UpdateResourceW(
            update,
            RT_MANIFEST,
            1usize as _,
            0,
            bytes.as_ptr().cast(),
            bytes.len() as _,
        );
        if ok == 0 {
            let err = io::Error::last_os_error();
            EndUpdateResourceW(update, 1);
            return Err(err);
        }
        if EndUpdateResourceW(update, 0) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
fn seed(src: &Path, dst: &Path) -> io::Result<()> {
    // A user's existing JSON takes priority over a newly bundled default.
    if dst.try_exists()? || dst.with_extension("json").try_exists()? {
        return Ok(());
    }
    if !src.try_exists()? {
        let legacy = src.with_extension("json");
        if legacy.try_exists()? {
            Config::import_json(&legacy, dst)?;
        }
        return Ok(());
    }
    let content = fs::read(src)?;
    match fs::File::create_new(dst) {
        Ok(mut file) => std::io::Write::write_all(&mut file, &content),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && dst.is_file() => Ok(()),
        Err(e) => Err(e),
    }
}
pub fn install(remove: bool, launch: bool) -> io::Result<()> {
    if !token(unsafe { GetCurrentProcess() }).0 {
        return Err(io::Error::other("此操作需要管理员权限"));
    }
    let source = std::env::current_exe()?;
    let exe = target();
    let dir = exe.parent().unwrap();
    if source == exe {
        return Err(io::Error::other("请从便携版执行安装或卸载"));
    }
    unsafe {
        let host = FindWindowW(HOST, null());
        if !host.is_null() {
            let mut pid = 0;
            GetWindowThreadProcessId(host, &mut pid);
            let app = Owned(OpenProcess(PROCESS_SYNCHRONIZE, 0, pid));
            PostMessageW(host, WM_CLOSE, 0, 0);
            if app.0.is_null() || WaitForSingleObject(app.0, 5000) != WAIT_OBJECT_0 {
                return Err(io::Error::other("请先退出 CursorBall"));
            }
        }
    }
    let auto = startup();
    if remove {
        if exe.exists() {
            fs::remove_file(&exe)?;
        }
        if auto.is_some_and(|s| {
            s.trim_matches('"')
                .eq_ignore_ascii_case(&exe.to_string_lossy())
        }) {
            set_startup(None)?;
        }
        let status = powershell(include_str!("remove-cert.ps1")).status()?;
        if !status.success() {
            return Err(io::Error::other("证书清理失败"));
        }
        let _ = fs::remove_dir(dir);
        message("CursorBall", "系统覆盖版已卸载。", MB_OK);
    } else {
        fs::create_dir_all(dir)?;
        seed(&source.with_file_name(FILE_NAME), &dir.join(FILE_NAME))?;
        let staged = dir.join("CursorBall.new.exe");
        fs::copy(&source, &staged)?;
        embed_manifest(&staged, include_bytes!("uiaccess.manifest"))?;
        let status = powershell(include_str!("sign.ps1"))
            .env("CursorBall_SIGN_TARGET", &staged)
            .status()?;
        if !status.success() {
            return Err(io::Error::other("签名失败，未替换已安装版本"));
        }
        fs::rename(&staged, &exe)?;
        if auto.is_some() {
            set_startup(Some(&exe))?;
        }
        if launch {
            launch_installed(false)?;
        }
    }
    Ok(())
}
#[test]
fn preserve_config() {
    let dir = std::env::temp_dir().join(format!("fluid-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("source.toml");
    let dst = dir.join("existing.toml");
    fs::write(&src, b"[trail]\nstyle='neon'").unwrap();
    seed(&src, &dst).unwrap();
    assert_eq!(fs::read(&dst).unwrap(), fs::read(&src).unwrap());
    fs::write(&dst, b"future = true").unwrap();
    seed(&src, &dst).unwrap();
    assert_eq!(fs::read(&dst).unwrap(), b"future = true");
    fs::remove_file(&dst).unwrap();
    let legacy = dst.with_extension("json");
    fs::write(&legacy, r#"{"trailStyle":"fluid"}"#).unwrap();
    seed(&src, &dst).unwrap();
    assert!(!dst.exists());
    assert_eq!(
        Config::open(&dst).unwrap().trail.color_mode,
        crate::config::TrailColorMode::default()
    );
    fs::remove_file(&src).unwrap();
    fs::remove_file(&dst).unwrap();
    seed(&dst, &src).unwrap();
    assert_eq!(
        Config::load(&src).unwrap().trail.color_mode,
        crate::config::TrailColorMode::default()
    );
    fs::remove_file(src).unwrap();
    fs::remove_file(legacy).unwrap();
    fs::remove_dir(dir).unwrap();
}
