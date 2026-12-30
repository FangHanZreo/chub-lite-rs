# Xiaomi C-HUB 替换重构计划

> 目标：用一个轻量工具替代 `Xiaomi C-HUB`，保留真正有用的音箱控制能力，把常驻内存从约 450 MB 降到 50 MB 以内。
> 适用设备：REDMI 电脑音箱 2 Pro / 2 Pro 套装（型号 OH31P，厂商北京悦米科技）。
> 说明：原软件只有编译产物（Electron asar + V8 字节码），没有源码，因此本计划是**重新实现**而非在原工程上重构。
> 当前状态：Rust 正式版 `chub-lite-rs/` 已可用；Python 验证版 `chub-lite/` 已于 2026-12-11 移出工作区，存档在 `C:\Users\yd_xf\WorkBuddy\_archive\chub-lite-python-2026-12-11`。

---

## 1. 现状评估（基于本机实测）

| 项目 | 实测结果 |
| --- | --- |
| 原应用 | MSIX/Store 包 `BeijingYuemeTechnologyCo.XiaomiC-HUBPreview2` 2.4.3.0 |
| 安装体积 | 约 584 MB，其中 `app.asar` 约 111 MB |
| 进程 | 4 个：主进程 + GPU + NetworkService + Renderer（Electron/Chromium 架构） |
| 内存 | 工作集约 454 MB / 私有内存约 390 MB |
| 自启情况 | 无启动项、无服务、无计划任务；有「后台应用」权限登记 |
| 硬件 | REDMI 电脑音箱 2 Pro 套装，已连接 USB 通道；VID `0x2717` / PID `0xD009`（套装版） |
| HID 接口 | MI_04：usage page `0xFF00` / usage `0x55AA`，输入/输出报告 257 字节、Feature 报告 129 字节；MI_03 是标准音频控制接口 |
| 通信方式 | `node-hid` + `usb`(libusb) 走 **USB HID 自定义报告**，不需要厂商驱动 |

### 已提取的协议事实（来自本机安装包内的前端代码）

- 产品 ID 白名单：
  - 中文版 B03：`[53251, 53252, 53259, 53260]` → `0xD003, 0xD004, 0xD00B, 0xD00C`
  - 英文版 B03：`[53255, 53256]`
  - 套装版 B03：`[53257, 53258]` → 本机实测为 `0xD009`（53257）。
  - 厂商 ID 实测确认为 `0x2717`（小米）。
- 报文格式（B03-HID）：`A5 5A FC 03 <命令> <长度> <数据...> 16`
  - 状态读取走 **Feature 报告**：`SET_FEATURE` 下发 `BaseQuery = A5 5A FC 03 90 03 00 16`，再 `GET_FEATURE` 读回 TLV 状态。
  - 状态响应（去掉 report id 0 后）：`A5 5A FC <长度> 90 03 <TLV...>`，TLV 形如 `[参数号][长度][值]`。
  - 写命令走 **Output 报告**（WriteFile），设备回显同一命令作为 ACK；B02 固件的头部是 `A5 5A FC <命令> <长度> <数据...> 16`，需要版本分支。
- 命令码（十进制）：
  - 灯效 `48`、灯光 `49`、提示音 `50`、RGB 开关 `52`
  - EQ 索引 `64`、音效开关 `65`
  - 恢复出厂 `114`、重启 `115`、音量 `116`
  - 休眠开关 `128`、休眠时长 `129`、待机开关 `131`、待机时长 `132`
  - 通道 `133`、通道提示音开关 `134`、通道提示音量 `135`
  - 配色 `137`、流光速度 `138`
- 固件升级由独立的原生工具 `IAPBurner.exe` / `upgrade_flash.exe` 完成。

**结论：控制协议是清晰的定长 HID 命令，替换在技术上是可行的；固件 OTA 部分风险高，不在替换范围内。**

---

## 2. 目标与边界

### 必须保留
1. 五种 EQ 音效切换与自定义 EQ 参数读写
2. RGB 灯效开关、六种预设灯效、亮度/速度
3. 音量、通道（USB / 蓝牙 / AUX）、混合通道
4. 休眠 / 待机开关与时长
5. 设备信息读取（固件版本、连接状态）
6. 恢复出厂、重启

### 明确不做（风险 / 收益不匹配）
- 固件在线升级与刷机（写入失败可能变砖，且原工具已足够稳定）
- 账号登录、云服务、自动更新服务器
- 复刻原界面视觉与图标（避免版权风险）

### 量化目标
| 指标 | 现状 | 目标 |
| --- | --- | --- |
| 常驻进程数 | 4 | 1 |
| 常驻内存 | ~450 MB | ≤ 50 MB |
| 冷启动 | 数秒 | ≤ 1 s |
| 安装包体积 | 584 MB | ≤ 15 MB |
| 后台服务 / 自启 | 有后台权限登记 | 默认无，可选 |

---

## 3. 技术选型

| 方案 | 栈 | 预估体积 / 内存 | 适用 |
| --- | --- | --- | --- |
| **A（推荐）** | Rust + `hidapi-rs` + `tray-icon` | ~8 MB / < 20 MB | 最终形态，单文件分发，无运行时依赖 |
| B（快速验证） | Python 3.12 + `hidapi` + `pystray` | ~20 MB / 30–50 MB | P0/P1 阶段验证协议，开发最快 |
| C（要好看的界面） | Tauri 2（Rust + WebView2） | ~15 MB / 60–80 MB | 需要复杂面板时，仍远低于 Electron |
| 不推荐 | Electron 重写 / WPF / 直接包装原 exe | 与现状相当或更差 | 未解决根本问题 |

**建议路径：先用 B 验证协议（1–2 天），确认后用 A 做正式版。** 协议层代码可原样移植到 Rust。

**2026-12-11 决策**：正式版采用方案 A——Rust + 原生托盘 + 小面板，不做 Tauri 页面；追求单文件分发和最低常驻内存。若以后需要复杂面板，再补 Tauri 前端，Rust 协议核心可复用。同日评估过 Go + Wails：可行，但 WebView2 常驻内存 80–150 MB，对“托盘 + 小面板”偏重，最终未采用。

---

## 4. 阶段计划

### P0 · 协议验证（2026-12-11 已完成）
1. ✅ 音箱切到 USB 通道后，系统在 `HIDClass` 枚举到 `VID_2717&PID_D009`，音频端点同时出现。
2. ✅ 枚举确认：控制接口为 MI_04（usage page `0xFF00` / usage `0x55AA`），输入/输出报告 257 字节、Feature 报告 129 字节。
3. ✅ 通过 Feature 报告拿到完整状态（98 字节 TLV），已解析出 EQ、灯效、亮度、音量、通道状态、休眠/待机、版本等字段。
4. ✅ 写命令验证：EQ 索引 `64` 写入 `1` 后状态回读为 `1`，再写回原值 `0` 成功；ACK 为命令原样回显。
5. ⬜ 剩余：逐条验证其余命令码的实际效果；B02 固件头部无实机，标记为「未验证」。

**产出**：`protocol/README.md`（完整命令表 + 字节样例）、`tools/probe.py`（可运行的探测/写入脚本）。
**验收**：能只读拿到设备状态，且已可靠切换并恢复 EQ——P0 验收通过。

### P1 · 核心 CLI（骨架已完成，2026-12-11）
项目目录：`chub-lite/`，Git 仓库位于 master 分支，已提交 4 个 commit。

已实现子命令：
```
chubctl status [--json] / info
chubctl devices
chubctl eq <0-4>
chubctl light <0-5>
chubctl volume <0-100>
chubctl rgb on|off
chubctl channel usb|bluetooth|aux|mix
chubctl sleep <分钟|off>
chubctl standby <分钟|off>
chubctl config save|show|restore [--dry-run]
chubctl set <CMD> <VALUE> [--no-verify] [--dry-run]
```
- 所有写命令支持 `--dry-run`，只打印报文不发送；`config restore --dry-run` 会列出完整命令序列。
- Python 3.9+，纯 ctypes，无第三方依赖；报文编解码集中在 `protocol.py`，10 个单元测试全部通过。
- 已实机验证上述子命令；测试写入均使用与当前状态相同的值，用户设置未被改变。
- 连续写命令需要 0.3 秒间隔，`Speaker.write_command` 已内置节流，否则第二条会返回 `WinError 31`。
- 待补：TOML 配置文件、正式版 Rust 移植。

**验收**：CLI 已能脱离原软件读取全部状态并写入主要设置；剩余子命令补齐后达到 P1 完整验收。

### P2 · 托盘程序（骨架已完成，2026-12-11）
- 新增 `src/chub_lite/tray.py`，纯 ctypes Win32 实现，仍无第三方依赖。
- 单进程常驻托盘：左键打开状态面板（只读状态 + 刷新/退出），右键菜单包含 EQ、灯效、RGB、音量 ±5、通道、退出。
- 注册 HID 设备接口通知，处理 `WM_DEVICECHANGE` 的到达/移除；断开时关闭句柄、不轮询、不崩溃。
- 开机自启开关：`chubctl tray --install-autostart` / `--remove-autostart`，写 HKCU Run，默认不启用。
- 状态栏提示显示当前 EQ/音量/通道等摘要。
- 验证：`chubctl tray --smoke` 通过；实际托盘进程启动后无异常（验证后已停止）。
- 待补：面板信息更丰富、图标自定义、音频设备变化联动、长时间稳定性测试。

### P3 · 迁移与替换（配置快照已完成，系统改动待确认）
1. ✅ 新工具已保存当前 26 项配置快照：`chubctl config save`，默认路径 `%APPDATA%\chub-lite\config.json`。
2. ✅ 新增 `chubctl config restore` / `config show`，可在需要时把快照写回音箱。
3. ⬜ 关闭原软件后台权限：`设置 → 隐私和安全性 → 后台应用`（未执行，等待确认）。
4. ⬜ 退出并卸载 `Xiaomi C-HUB`（设置或 `Remove-AppxPackage`）（未执行，等待确认）。
5. ⬜ 观察 7 天：声音、灯效、EQ 是否稳定；保留原安装包或记录版本号以便回滚。

注意：卸载后将失去官方固件升级入口；新工具明确不做 OTA。

### P4 · 可选增强（按需）
- 全局快捷键切换 EQ / 静音
- 场景配置（游戏 / 观影 / 夜深）一键下发多条命令
- 多音箱支持（按 PID 区分）
- 固件信息只读展示，升级按钮跳转官方商店页

### Rust 正式版进度（2026-12-11）
- 工具链：`rustc` / `cargo` 1.100.1，VS 2022 Build Tools 已装，链接测试通过；rustup 通过清华镜像下载。
- 工作区 `chub-lite-rs/` 已建立，零外部 crate：
  - `chub-protocol`：报文、TLV、状态解析，6 个测试通过。
  - `chub-hid`：裸 Win32 FFI，HID 枚举/Feature/Output 报告。
  - `chubctl`：status / devices / eq / light / volume / rgb / channel / sleep / standby / set。
- release 单文件 0.15 MB；实机读取状态、写入 EQ 均验证通过。
- 托盘已移植到 Rust：`tray.rs` 用裸 FFI 实现 `Shell_NotifyIconW`、隐藏消息窗口、右键菜单、状态面板、`WM_DEVICECHANGE` 热插拔、HKCU Run 自启开关；`tray --smoke` 通过。
- 已补 `config save/show/restore`（默认 `%APPDATA%\chub-lite\config.conf`）和所有写命令的 `--dry-run`；实机恢复 19 条命令验证通过，状态未变。
- 托盘交互已验证：左键开面板、面板文本/刷新、菜单命令、右键菜单弹出与关闭、WM_CLOSE、退出；脚本 `chub-lite-rs/tools/tray_click_test.py`。
- 已出可分发包：`chub-lite-rs/dist/chub-lite-0.1.0-win64.zip`（约 182 KB），内含无控制台 `chub-lite.exe`、`chubctl.exe` 和 `README.txt`。
- 面板已加音量滑条与“音量 N%”；音效/灯效使用原软件中文名。
- RGB 根因已定位并修复：写入后**不能立即读 InputReport**。正确流程是 HID OUT 报告写入 → 等 0.2–0.3 秒 → Feature 查询回读状态；发送前重新打开句柄。修复后 `chubctl rgb off` / `rgb on` 实机切换成功，设备无卡死。
- 托盘 RGB 恢复为状态感知：已开只显示“关闭 RGB”，已关只显示“打开 RGB”，发送前再次校验并加 1 秒冷却；端到端“关闭→打开”通过。
- 写入前后各留 0.2–0.3 秒（RGB 写后 0.6 秒）；托盘 RGB 操作后延迟 1.2 秒再刷新面板，状态读取失败会重开设备重试 2 次。
- 参考第三方实现 `beiying1338/xiaomi-c-hub-web` 的 `writeOut`：写走 OUT，读状态走 Feature。
- 已加应用/托盘图标（`assets/chub-lite.ico`，rc.exe 编译进 exe）；待补功能清单见 `chub-lite-rs/FEATURES.md`。
- 高 DPI 优化：manifest 声明 system DPI aware，布局/字体按 DPI 缩放（144 DPI 下窗口 705×525），状态面板改用 CRLF 换行并缩短标签，文字不再发虚或挤成一行。
- 待做：按清单补灯光亮度/提示音/EQ 编辑器等；代码签名、自动更新、长时间稳定性观察。

---

## 5. 代码结构（Rust 正式版，已落地）

```
chub-lite-rs/
├── Cargo.toml                 # workspace
├── crates/
│   ├── protocol/              # chub-protocol：报文、TLV、状态解析
│   ├── hid/                   # chub-hid：裸 Win32 FFI（SetupAPI/HID/kernel32）
│   └── chubctl/               # chubctl 二进制：CLI
└── target/
```

- 零外部 crate：不依赖 `windows` / `hidapi`，直接 `extern "system"` 声明 Win32 API。
- 托盘阶段可新增 `crates/tray/`，或直接放进 `chubctl`。

---

## 6. 测试与验证

- **单元**：报文字节级 golden test（如 `BaseQuery` 必须等于 `A5 5A FC 03 90 03 00 16`）。
- **集成**：真机逐条命令验证，记录固件版本；每次改动至少回归 EQ + 灯效 + 音量。
- **兼容性**：中文版 / 英文版 / 套装版 PID 分别验证；无法覆盖的明确标注。
- **安全**：任何写操作前校验参数范围；设备断开时命令队列超时退出，不阻塞托盘。
- **对比验收**：用任务管理器记录替换前后内存与进程数，作为交付证据。

---

## 7. 风险清单

| 风险 | 影响 | 缓解 |
| --- | --- | --- |
| 实机 VID/PID 与提取的 PID 列表不一致 | P0 阻塞 | 用 HID 枚举兜底，按 usage page 过滤 |
| B02 / B03 报文差异 | 命令无效 | 版本分支 + 只读探测后再写 |
| 固件升级误操作导致变砖 | 高 | 明确不做 OTA，升级引导至官方工具 |
| 热插拔时 COM/HID 句柄失效 | 崩溃 | 统一错误类型 + 自动重连 |
| 复刻 UI 版权风险 | 合规 | 自绘界面，不复用原图标与文案素材 |

---

## 8. 下一步

需要用户配合的一件事：**把 REDMI 电脑音箱接上并切到 USB 通道**，然后我可以直接执行 P0：
1. 枚举 HID 设备拿到真实 VID/PID 和报告长度；
2. 写出 `tools/probe.py` 并跑一遍只读探测；
3. 用实测结果校正本计划中的命令表。

如果不方便接音箱，也可以先把 P0 的探测脚本和项目骨架搭好，等接上设备再跑验证。
