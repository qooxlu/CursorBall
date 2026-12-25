use crate::win::*;
pub const TOGGLE: usize = 1;
pub const PANEL: usize = 2;
pub const AUTOSTART: usize = 3;
pub const ACCESS: usize = 4;
pub fn tray(host: HWND, visible: bool, active: bool) {
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: host,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: application_icon(true),
            ..Default::default()
        };
        let tip = wide(if active {
            "CursorBall · 运行中"
        } else {
            "CursorBall · 已暂停"
        });
        data.szTip[..tip.len()].copy_from_slice(&tip);
        if !visible {
            Shell_NotifyIconW(NIM_DELETE, &data);
        } else if Shell_NotifyIconW(NIM_MODIFY, &data) == 0 {
            Shell_NotifyIconW(NIM_ADD, &data);
        }
    }
}
pub fn menu(host: HWND, active: bool, auto: bool, installed: bool) -> usize {
    unsafe {
        let popup = CreatePopupMenu();
        let item = |id, text: &str| {
            AppendMenuW(popup, MF_STRING, id, wide(text).as_ptr());
        };
        item(PANEL, "编辑 config.toml…");
        item(
            TOGGLE,
            if active {
                "暂停特效"
            } else {
                "恢复特效"
            },
        );
        item(
            AUTOSTART,
            if auto {
                "取消开机启动"
            } else {
                "开机启动"
            },
        );
        item(
            ACCESS,
            if installed {
                "卸载系统界面覆盖…"
            } else {
                "启用系统界面覆盖…"
            },
        );
        AppendMenuW(popup, MF_SEPARATOR, 0, null());
        item(QUIT, "退出");
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        SetForegroundWindow(host);
        let cmd = TrackPopupMenu(
            popup,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            0,
            host,
            null(),
        );
        PostMessageW(host, WM_NULL, 0, 0);
        DestroyMenu(popup);
        cmd as _
    }
}
