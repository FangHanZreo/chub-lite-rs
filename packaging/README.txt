chub-lite 0.1.0 (Windows x64)
=============================

REDMI 电脑音箱 2 Pro / 2 Pro 套装 的轻量控制工具。
非官方工具，与小米公司无关联。

系统要求
--------
Windows 10 / 11 64 位。
不需要安装 Python、.NET、WebView2 或任何运行时。
界面按系统 DPI 缩放，150% / 200% 缩放下文字保持清晰。

快速开始
--------
1. 双击 chub-lite.exe，任务栏右下角会出现托盘图标
   （可能被收进 ^ 溢出区）。
2. 左键图标：打开状态面板。面板分为“声音与灯光”“设备与固件”两组，
   显示音效、灯效、亮度、RGB、音量、通道、休眠/待机、低音炮、
   固件版本和十段 EQ；拖动音量滑条即可调节，停手后自动写入并回读。
   面板底部还有“开机时自动启动”复选框，以及“刷新”“退出”按钮。
   未连接音箱时面板会显示断线说明，重新连上后自动恢复。
3. 右键图标：菜单会勾选当前已选的音效、灯效、输入通道和 RGB 灯光，
   并在音量调节上方显示当前音量；断线或状态未知时这些项为灰色。
   可选择音效 / 灯效 / RGB 灯光开关 / 音量 ±5 / 输入通道 /
   开机自启 / 退出。

命令行
------
chubctl.exe 是命令行工具，常用命令：

  chubctl.exe status
  chubctl.exe eq 2
  chubctl.exe light 1
  chubctl.exe volume 30
  chubctl.exe rgb on
  chubctl.exe channel usb
  chubctl.exe sleep 10
  chubctl.exe standby 3
  chubctl.exe set 0x40 2

所有写命令都支持 --dry-run，只打印报文不发送：

  chubctl.exe eq 2 --dry-run

配置保存与恢复
--------------
  chubctl.exe config save
  chubctl.exe config show
  chubctl.exe config restore --yes

默认配置文件：
  %APPDATA%\chub-lite\config.conf

开机自启（可选，默认不启用）
----------------------------
可在状态面板底部勾选“开机时自动启动”，或右键托盘图标勾选“开机自启”。
两种方式显示的是同一个当前用户设置，取消勾选即移除。

也可以使用命令行：
  chubctl.exe tray --install-autostart
  chubctl.exe tray --remove-autostart

自启只写入当前用户的 HKCU Run 项；登录后启动无控制台的
chub-lite.exe，不会弹出命令行窗口。

卸载
----
右键托盘图标 -> 退出，然后删除本目录即可。
如果启用了开机自启，先执行上面的 --remove-autostart。

注意
----
- 本工具不包含固件升级功能。需要升级固件时请使用官方工具。
- 写入设置后会回读校验；连续命令之间有 0.3 秒间隔，避免设备忙。
- 写入后需要等待约 0.2 秒，再通过 Feature 查询回读状态；不要立即读 InputReport，
  否则部分命令会返回 31。工具已内置这个等待。
- 如果音箱出现无声或 HID 超时，拔掉 USB/电源 10 秒后重插即可恢复。
- 目前只在 REDMI 电脑音箱 2 Pro 套装（PID 0xD009）上实测过；
  其他 PID 型号未验证。
