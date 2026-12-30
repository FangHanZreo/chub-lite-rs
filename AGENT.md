# AGENT.md

面向在本仓库工作的 AI 编程代理。开始任务前先读本文件，再按需阅读 `docs/protocol/README.md`、`FEATURES.md` 和相关源码。

## 项目概览

- `chub-lite` 是 `Xiaomi C-HUB` 的轻量替代品，控制 REDMI 电脑音箱 2 Pro / 2 Pro 套装（USB HID，B03 协议分支）。
- Windows 专用，Rust 2021 workspace，**零外部 crate**：HID/托盘/界面全部用裸 Win32 FFI（`extern "system"`）实现。
- 目标是最小体积与低内存：release 单文件约 0.15 MB，常驻目标 ≤ 50 MB；不引入 WebView/Tauri/Electron。
- 当前版本 `0.1.0`。音效、灯效、亮度读取、RGB、音量、通道、休眠/待机、配置快照、托盘与自启已实现；待办见 `FEATURES.md`。
- 仅 B03 + PID `0xD009`（套装版）经实机验证；B02 与其他 PID 未验证。

## 仓库地图

| 路径 | 职责 |
| --- | --- |
| `README.md` | 面向用户的项目介绍、截图、安装与 CLI 使用、构建和限制说明。 |
| `crates/protocol/` | `chub-protocol`：报文、TLV/状态解析、命令码与名称。纯逻辑，无 Win32 依赖，新协议逻辑优先放这里并补字节级测试。 |
| `crates/hid/` | `chub-hid`：SetupAPI/HID/kernel32 FFI；枚举、打开设备、`Device::status`、`Device::write_command`。 |
| `crates/chubctl/src/main.rs` | `chubctl.exe`：CLI 入口，手写参数解析（无 clap）。 |
| `crates/chubctl/src/tray_main.rs` | `chub-lite.exe`：无控制台 GUI 入口（`#![windows_subsystem = "windows"]`），只启动托盘。 |
| `crates/chubctl/src/tray.rs` | 托盘消息循环、隐藏顶层消息窗口、含当前选中勾选的右键菜单、状态读写协调、音量防抖提交、热插拔与托盘提示。 |
| `crates/chubctl/src/panel.rs` | 固定尺寸状态面板的视图模型、纯布局/格式化函数与 GDI 离屏绘制；不直接访问 HID 或注册表。 |
| `crates/chubctl/src/autostart.rs` | 当前用户开机自启：查询/设置 `HKCU\...\Run\chub-lite`，优先注册同目录无控制台 `chub-lite.exe`，否则回退 `chubctl.exe tray`。 |
| `crates/chubctl/src/config.rs` | 配置快照读写与恢复，默认 `%APPDATA%\chub-lite\config.conf`，行格式 `param.<参数号>=v1,v2,...`。 |
| `crates/chubctl/build.rs`、`app.rc`、`app.manifest` | 用 `rc.exe` 编译图标与高 DPI manifest 并链接进两个 exe。 |
| `docs/protocol/README.md` | 实测 HID 协议事实（报文、参数表、报告长度）。协议有变化时同步此文档。 |
| `docs/Xiaomi-C-HUB-替换重构计划.md`、`docs/memory/` | 目标、技术选型、进度与每日工作记忆。 |
| `FEATURES.md` | 功能清单与优先级；完成或新增待办时更新。 |
| `tools/` | Python 辅助脚本（托盘点击测试、图标生成/提取），不属于 Rust 构建。 |
| `packaging/README.txt` | 分发包内附的用户说明；用户可见行为变化时同步。 |
| `dist/`、`target/` | 构建/打包产物，已被 `.gitignore` 忽略。 |

## 常用命令

```powershell
# 全部单元测试（不访问真实设备）
cargo test --workspace

# 构建；输出 target\release\chubctl.exe 与 chub-lite.exe
cargo build --release --workspace

# CLI（crate 内有两个 bin，必须指定 --bin）
cargo run -p chubctl --bin chubctl -- status
cargo run -p chubctl --bin chubctl -- eq 2 --dry-run
cargo run -p chubctl --bin chubctl -- tray --smoke

# 托盘交互测试（见下方警告）
python tools/tray_click_test.py target\debug\chub-lite.exe
```

- 构建依赖 MSVC Build Tools 与 Windows SDK 的 `rc.exe`（`build.rs` 会在 `Windows Kits\10\bin\<版本>\x64\` 下查找，其次依赖 `PATH`）。
- `tray_click_test.py` 会启动托盘并真实下发 EQ/灯效/RGB/通道命令（RGB 会关闭再恢复），还会触发音量滑条写入；只在接有音箱且允许改动其设置时运行。脚本按进程号定位自己启动的托盘，不会把桌面版 `chub-lite.exe` 当成测试对象；它只读取、不切换自启注册表。
- 无独立打包脚本；发布前按 `packaging/README.txt` 核对说明与 `dist/SHA256.txt`。

## 协议与硬件雷区（必须遵守）

- 控制接口是 `VID_2717` 下 usage page `0xFF00` / usage `0x55AA` 的接口（本机为 MI_04）；MI_03 不是控制通道。报告缓冲区第 0 字节是 report id `0`，命令从第 1 字节开始，其余补零。
- 状态读取：`HidD_SetFeature(status_query)` → `HidD_GetFeature` → `Status::parse`；查询帧固定为 `A5 5A FC 03 90 03 00 16`。
- TLV 解析必须**跳过**参数号 0 的零填充，不能遇到就中断；新增状态字段时保持对未知参数容错。
- **写命令只能走 HID OUT 报告**：`WriteFile` 后等待 0.2–0.3 秒再用 Feature 查询回读（RGB 需 0.6 秒）。**不要紧接着读 InputReport**，否则返回错误 31 并卡住句柄。
- 连续写命令至少间隔 0.3 秒，否则设备忙。`Device::write_command` 已内置重新打开句柄、写前 200 ms、命令间隔 300 ms、写后等待（RGB 600 ms）并回读状态；新增写路径必须经它，不要绕过或自行删减等待。
- `HidP_GetCaps` 成功返回值是 `0x00110000`（`HIDP_STATUS_SUCCESS`），不是 0。
- RGB 必须走 `rgb`/托盘的“先查状态再写”路径：写前校验、状态感知菜单、约 1 秒冷却；`set 52 ...` 被有意拒绝。
- 数值换算以 `crates/protocol/src/lib.rs` 为准：音量原始值 `0..=16` 映射 `0..=100%`（16 特判为 100）；灯光状态为 `raw × 10`；EQ 十段为 `raw - 6`；通道值定位状态字节中第一个 `== 2` 的位置。
- 音效/灯效中文名是原软件名称，已有测试断言；界面文案为中文，状态面板文本必须用 `\r\n` 换行，布局需随 DPI 缩放。

## 安全边界与工作习惯

- 实机写操作前优先用 `--dry-run` 打印报文；验证时使用与当前状态相同的值，或在改动前 `config save`、结束后 `config restore` 恢复用户设置。
- 未经用户明确要求，不执行恢复出厂（114）、重启（115）、固件刷写/OTA；OTA 明确不在项目范围内。不卸载、不禁用原 `Xiaomi C-HUB` 或修改系统级设置。自启只通过现有命令写 HKCU `Run` 下的 `chub-lite`，默认关闭。
- 不新增第三方 crate、不引入 GUI 框架或额外运行时，除非用户明确同意并接受体积/内存代价。
- 保持现有极简风格：错误与 CLI 输出用中文，标识符/注释可用英文或中文；不重构无关代码。
- 修改后至少运行 `cargo test --workspace`；涉及 UI 或设备行为时说明哪些经实机验证、哪些未验证，不要把未上机的改动写成“已实测”。
- 行为或进度变化时同步 `FEATURES.md`，协议事实变化时同步 `docs/protocol/README.md`，用户可见变化同步 `packaging/README.txt`。
