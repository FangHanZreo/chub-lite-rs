# chub-lite

REDMI 电脑音箱 2 Pro / 2 Pro 套装的轻量控制工具，用于替代常驻内存较高的 Xiaomi C-HUB。只保留真正有用的音箱控制能力，单进程、原生 Win32 界面、零第三方 Rust 依赖。

> 非官方工具，与小米公司无关联。目前仅 REDMI 电脑音箱 2 Pro 套装（VID `0x2717` / PID `0xD009`，B03 协议）经实机验证。

![chub-lite 状态面板](docs/screenshots/state-panel.png)

## 特性

- **单进程托盘**：原生 Win32 托盘、隐藏消息窗口、小状态面板，不依赖 Electron、WebView2、.NET 或 Python 运行时。
- **轻量分发**：Rust 工作区无外部 crate，release 下 `chub-lite.exe` 约 200 KB。
- **状态总览**：EQ 音效、灯效、亮度、RGB、音量、输入通道、休眠/待机、低音炮连接、固件版本和十段 EQ。
- **常用控制**
  - 5 种 EQ 预设：均衡全频、强劲低音、纯净人声、震撼游戏、沉浸影院
  - 6 种灯效：拾音律动 2.0、时尚霓虹 2.0、星空闪烁、梦幻极光 2.0、温暖炉火 2.0、纯色呼吸 2.0
  - 音量、RGB 开关、输入通道（USB / 蓝牙 / AUX / 混合）
  - 休眠、待机开关与时长
- **托盘菜单显示当前选择**：音效、灯效、输入通道与 RGB 灯光带原生勾选标记，并显示当前音量；断线或状态未知时相关项置灰。
- **状态面板**：按 DPI 缩放的分组卡片布局，带连接徽标、音量滑条、操作提示和断线视图；音量写入后回读并保持面板、托盘提示、菜单一致。
- **配置快照**：保存 / 查看 / 恢复音箱设置，支持 `--dry-run`。
- **开机自启**：面板复选框、托盘菜单与 CLI 均支持，默认关闭，仅写入当前用户 `HKCU\...\Run`，启动无控制台 GUI。
- **实机验证过的写入流程**：写入前后等待并节流，RGB 写后延长等待，避免设备忙或句柄失效。

## 界面

状态面板：

![状态面板](docs/screenshots/state-panel.png)

托盘主菜单（当前 RGB 为开启状态，因此「RGB 灯光」带勾，并显示当前音量）：

![托盘菜单](docs/screenshots/tray-menu.png)

音效子菜单（当前为「均衡全频」）：

![音效子菜单](docs/screenshots/tray-menu-eq.png)

## 快速开始

系统要求：Windows 10 / 11 64 位。将音箱通过 USB 连接到电脑并切换到 USB 通道。

已打包版本位于 [`dist/chub-lite-0.1.0-win64.zip`](dist/chub-lite-0.1.0-win64.zip)，解压后包含：

| 文件 | 用途 |
| --- | --- |
| `chub-lite.exe` | 无控制台托盘程序（GUI） |
| `chubctl.exe` | 命令行工具 |
| `README.txt` | 分发包内附使用说明 |

1. 双击 `chub-lite.exe`，托盘图标出现在任务栏右下角（可能位于 `^` 溢出区）。
2. 左键图标打开状态面板；拖动音量滑条即可调节，停手后自动写入并回读。
3. 右键图标打开控制菜单，可选择音效、灯效、RGB、音量 ±5、输入通道、开机自启等。
4. 右键菜单选择「退出」，或点击面板上的「退出」按钮结束程序。

也可以在仓库根目录直接运行构建产物 `target\release\chub-lite.exe`。

## 命令行 `chubctl`

```powershell
chubctl status                 # 也可以写 info
chubctl devices                # 列出厂商 ID 为 0x2717 的 HID 接口

chubctl eq <0-4>
chubctl light <1-6>
chubctl volume <0-100>
chubctl rgb on|off
chubctl channel usb|bluetooth|aux|mix
chubctl sleep <分钟|off>
chubctl standby <分钟|off>
chubctl set <参数号> <值>      # 原始单字节参数写入，例如 set 0x40 2
```

- `eq` 的 `0-4` 依次对应界面中的 5 个预设；`light` 的 `1-6` 对应 6 种灯效。
- 所有写命令支持追加 `--dry-run`，只打印待发送的十六进制报文，不访问设备。例如：`chubctl eq 2 --dry-run`。
- `set` 支持十进制或 `0x` 十六进制参数号/值，但 RGB 被有意拒绝：请使用会先校验当前状态的 `rgb on|off`。
- 写入成功后会打印设备回读的完整状态；写入失败返回非零退出码并输出错误。

### 配置快照

```powershell
chubctl config save                          # 保存当前设置
chubctl config show                          # 查看保存的设置
chubctl config restore --dry-run             # 只列出将发送的命令
chubctl config restore --yes                 # 直接写回；不加 --yes 会交互确认
```

- 默认文件：`%APPDATA%\chub-lite\config.conf`
- 可用 `--path FILE` 或 `--path=FILE` 指定其他文件。
- 文件是简单的键值格式，例如 `param.64=0`、`param.140=6,6,...`。

### 开机自启

三种方式操作的是同一个当前用户设置：

1. 状态面板底部勾选「开机时自动启动」。
2. 托盘右键菜单勾选「开机自启」。
3. 命令行：

```powershell
chubctl tray --install-autostart
chubctl tray --remove-autostart
```

启用时优先注册同目录下无控制台的 `chub-lite.exe`（绝对路径加引号）；只有找不到 GUI 版时才回退为 `"<当前 exe>" tray`。自启项写入 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\chub-lite`，不需要管理员权限，默认不启用。

### 其他托盘入口

```powershell
chubctl tray            # 在当前控制台进程中运行托盘
chubctl tray --smoke    # 启动托盘约 1 秒做初始化自检后退出
```

日常使用建议直接运行无控制台的 `chub-lite.exe`。

## 从源码构建

环境要求：

- Windows 10 / 11 x64
- Rust 工具链（stable，edition 2021；本仓库在 `rustc` / `cargo` 1.100.1 下验证）
- Visual Studio 2022 Build Tools（MSVC 链接器）
- Windows SDK 的 `rc.exe`（`crates/chubctl/build.rs` 会从 `Program Files (x86)\Windows Kits\10\bin\<版本>\x64` 查找，其次使用 `PATH`）

```powershell
# 单元测试（不需要连接音箱）
cargo test --workspace

# 调试构建 / release 构建
cargo build --workspace
cargo build --release --workspace
```

release 输出：

- `target\release\chub-lite.exe`
- `target\release\chubctl.exe`

项目不使用任何第三方 crate，不需要 `npm`、Python 或前端构建步骤。应用图标与高 DPI manifest 由 `build.rs` 编译进两个 exe。

### 实机 UI 回归脚本

```powershell
python tools\tray_click_test.py target\release\chub-lite.exe
```

脚本通过 Win32 消息驱动自己启动的托盘实例，验证面板尺寸、控件、音量防抖、菜单命令、刷新/退出/重开、自启勾选与注册表一致性。它只依赖 Python 标准库，但属于**实机写入测试**：会短暂关闭并恢复 RGB，并可能通过滑条写回当前音量，仅在接有音箱且允许时运行。脚本按进程号定位测试实例，不会操作桌面上已有的托盘程序，也不会切换自启注册表。

## 项目结构

```text
chub-lite-rs/
├── README.md
├── AGENT.md                       # 面向 AI 编程代理的仓库约定与雷区
├── FEATURES.md                    # 功能清单与后续计划
├── Cargo.toml                     # workspace：零外部依赖
├── crates/
│   ├── protocol/                  # chub-protocol：报文、TLV/状态解析、命令码
│   ├── hid/                       # chub-hid：裸 Win32 FFI（SetupAPI/HID/kernel32）
│   └── chubctl/                   # chubctl 包，产出两个 bin
│       ├── src/main.rs            # chubctl.exe CLI 入口
│       ├── src/tray_main.rs       # chub-lite.exe 无控制台 GUI 入口
│       ├── src/tray.rs            # 托盘、菜单、设备协调、音量防抖、热插拔
│       ├── src/panel.rs           # 面板视图模型、布局/格式化、GDI 绘制
│       ├── src/config.rs          # 配置快照
│       ├── src/autostart.rs       # 开机自启注册表与启动目标
│       ├── build.rs、app.rc、app.manifest
│       └── assets/chub-lite.ico
├── docs/
│   ├── protocol/README.md         # 实测 HID 协议与命令表
│   ├── memory/                    # 每日工作记录
│   ├── screenshots/               # 界面截图
│   └── Xiaomi-C-HUB-替换重构计划.md
├── packaging/README.txt           # 分发包内附用户说明
├── tools/                         # 实机托盘测试、图标生成/提取脚本
└── dist/                          # 本地打包产物（被 .gitignore 忽略）
```

## 协议与实现要点

控制通道是控制接口的 HID 自定义报告（本机为 MI_04，usage page `0xFF00` / usage `0x55AA`；MI_03 不是控制通道）：

- **读状态**：`SetFeature` 下发查询 `A5 5A FC 03 90 03 00 16`，再 `GetFeature` 读回 TLV 状态。
- **写设置**：`WriteFile` 发送 HID Output 报告，等待设备处理后再用 Feature 查询回读；RGB 写后等待更久，避免立即读 InputReport 返回错误 31。
- 命令帧格式（B03）：`A5 5A FC 03 <命令> 02 <值> 16`，例如 EQ 索引命令 `0x40`。
- 连续写命令间隔至少 0.3 秒；`chub-hid` 的 `Device::write_command` 已统一处理重开句柄、写前等待、命令间隔与写后回读。

完整的实测命令表、参数号、原始值与换算、报告长度和未验证项见 [`docs/protocol/README.md`](docs/protocol/README.md)。B02 固件与其他 PID 型号未实机覆盖。

## 安全边界与已知限制

- **不做固件升级 / OTA / 刷机**：风险高，继续使用官方工具；卸载原软件后将失去官方固件升级入口。
- 本工具不会卸载、禁用或修改原 Xiaomi C-HUB，也不会修改系统级设置；自启只写当前用户 Run 项。
- 目前只在 REDMI 电脑音箱 2 Pro 套装（PID `0xD009`）上实机验证；其他 PID 与英文版/中文版型号未覆盖。
- 面板中部分原始字段按协议现有语义展示，例如休眠/待机显示「开启 · 时长 N」而不额外假定单位；未知字段显示「—」。
- 如果设备写入异常或 HID 超时，拔掉音箱 USB/电源约 10 秒后重插通常即可恢复。
- 更新版可能包含尚未在更多固件/系统组合上验证的行为；对设备做批量写入前建议先用 `chubctl config save` 保存快照。

## 更多文档

- [功能清单与后续计划](FEATURES.md)
- [HID 协议实测记录](docs/protocol/README.md)
- [替换重构计划与阶段进展](docs/Xiaomi-C-HUB-替换重构计划.md)
- [仓库约定（供贡献者 / AI 代理）](AGENT.md)
- [分发包用户说明](packaging/README.txt)
