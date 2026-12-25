# CursorBall

在 Windows 上绘制自定义光标和流体拖尾。

```powershell
cargo build --release
.\target\release\CursorBall.exe
```

首次启动时，确认安装系统覆盖版并允许 Windows 管理员授权。安装器会签名并安装程序到 `Program Files\CursorBall`，之后普通启动会自动使用该版本。开始菜单和快速设置的覆盖取决于 Windows 是否授予 UIAccess，以及能否创建对应层级的叠层窗口。

- 开发时可用 `cargo run -- --portable` 直接运行当前构建。
- 已安装系统覆盖版时，可在管理员终端运行新构建的 `CursorBall.exe --install-uiaccess` 来更新它。
- 通过托盘菜单可编辑配置或卸载系统覆盖版。安装版读取 `%LOCALAPPDATA%\CursorBall\config.toml`，便携版读取 exe 同目录的配置。首次编辑时会用项目内置的默认配置创建文件。
