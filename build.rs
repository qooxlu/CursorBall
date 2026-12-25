use std::{env, fs, path::PathBuf, process::Command};

fn kits_root() -> PathBuf {
    if let Some(dir) = env::var_os("WindowsSdkDir").filter(|d| !d.is_empty()) {
        let path = PathBuf::from(dir);
        if path.join("bin").is_dir() {
            return path;
        }
    }
    for key in [
        r"HKLM\SOFTWARE\Microsoft\Windows Kits\Installed Roots",
        r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows Kits\Installed Roots",
    ] {
        let Ok(out) = Command::new("reg").args(["query", key, "/v", "KitsRoot10"]).output() else {
            continue;
        };
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(root) = text.lines().find_map(|line| {
            let rest = line.split_once("KitsRoot10")?.1;
            let value = rest.split_once("REG_SZ")?.1.trim();
            (!value.is_empty()).then(|| PathBuf::from(value))
        }) {
            if root.join("bin").is_dir() {
                return root;
            }
        }
    }
    PathBuf::from(env::var_os("ProgramFiles(x86)").expect("Windows SDK required"))
        .join(r"Windows Kits\10")
}

fn sdk_tool(name: &str) -> PathBuf {
    let kits = kits_root().join("bin");
    fs::read_dir(kits)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("x64").join(name))
        .filter(|p| p.is_file())
        .max()
        .unwrap_or_else(|| name.into())
}

fn main() {
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-changed=assets/cursor-ball.ico");
    println!("cargo:rerun-if-changed=assets/cursor-ball.rc");
    println!("cargo:rerun-if-env-changed=FXC");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let fxc = env::var_os("FXC").map_or_else(|| sdk_tool("fxc.exe"), PathBuf::from);
    for (stage, entry) in [("vs", "VSMain"), ("ps", "PSMain")] {
        let status = Command::new(&fxc)
            .args([
                "/nologo",
                "/O3",
                "/Ges",
                "/T",
                &format!("{stage}_4_0"),
                "/E",
                entry,
                "/Fo",
            ])
            .arg(out.join(format!("{stage}.cso")))
            .arg("shaders/fluid_cursor.hlsl")
            .status()
            .expect("Install Windows SDK or set FXC to fxc.exe");
        assert!(status.success(), "HLSL compilation failed for {entry}");
    }
    let resources = out.join("cursor-ball.res");
    let status = Command::new(sdk_tool("rc.exe"))
        .args(["/nologo", "/fo"])
        .arg(&resources)
        .arg("assets/cursor-ball.rc")
        .status()
        .expect("Install the Windows SDK to compile the application icon");
    assert!(
        status.success(),
        "Windows application icon compilation failed"
    );
    println!("cargo:rustc-link-arg-bins={}", resources.display());
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='amd64' publicKeyToken='6595b64144ccf1df' language='*'"
    );
}
