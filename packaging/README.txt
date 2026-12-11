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
2. 左键图标：打开状态面板，显示 EQ、灯效、音量、通道、
   固件版本等；面板里有音量滑条，可直接拖动调节并显示当前音量。
3. 右键图标：切换音效 / 灯效 / RGB / 音量 ±5 / 输入通道，
   或退出。RGB 根据当前状态只显示可执行的动作（已开时只显示
   “关闭 RGB”，已关时只显示“打开 RGB”）。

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
  chubctl.exe tray --install-autostart
  chubctl.exe tray --remove-autostart

卸载
----
右键托盘图标 -> 退出，然后删除本目录即可。
如果启用了开机自启，先执行上面的 --remove-autostart。

注意
----
- 本工具不包含固件升级功能。需要升级固件时请使用官方工具。
- 写入设置前会回读校验；连续命令之间有 0.3 秒间隔，避免设备忙。
- 写入后需要等待约 0.2 秒，再通过 Feature 查询回读状态；不要立即读 InputReport，
  否则部分命令会返回 31。工具已内置这个等待。
- 如果音箱出现无声或 HID 超时，拔掉 USB/电源 10 秒后重插即可恢复。
- 目前只在 REDMI 电脑音箱 2 Pro 套装（PID 0xD009）上实测过；
  其他 PID 型号未验证。
