"""Drive the Rust tray with Win32 messages to verify panel and menu handling."""

import ctypes
import re
import subprocess
import sys
import time
from ctypes import wintypes

user32 = ctypes.WinDLL("user32", use_last_error=True)

WM_COMMAND = 0x0111
WM_CLOSE = 0x0010
WM_GETTEXT = 0x000D
WM_CANCELMODE = 0x001F
WM_APP_TRAY = 0x8001
WM_HSCROLL = 0x0114
WM_LBUTTONUP = 0x0202
WM_RBUTTONUP = 0x0205
TBM_SETPOS = 0x0405
VK_ESCAPE = 0x1B
KEYEVENTF_KEYUP = 0x0002

user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.FindWindowW.restype = wintypes.HWND
user32.FindWindowExW.argtypes = [wintypes.HWND, wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.FindWindowExW.restype = wintypes.HWND
user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.SendMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user32.SendMessageW.restype = ctypes.c_ssize_t
user32.IsWindow.argtypes = [wintypes.HWND]
user32.keybd_event.argtypes = [wintypes.BYTE, wintypes.BYTE, wintypes.DWORD, ctypes.c_void_p]


def wait_window(class_name, title=None, timeout=3.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        hwnd = user32.FindWindowW(class_name, title)
        if hwnd:
            return hwnd
        time.sleep(0.05)
    return None


def read_control_text(panel, class_name):
    control = user32.FindWindowExW(panel, None, class_name, None)
    if not control:
        return ""
    buffer = ctypes.create_unicode_buffer(2048)
    user32.SendMessageW(control, WM_GETTEXT, 2048, ctypes.addressof(buffer))
    return buffer.value


def read_edit_text(panel):
    return read_control_text(panel, "Edit")


def press_key(vk):
    user32.keybd_event(vk, 0, 0, None)
    user32.keybd_event(vk, 0, KEYEVENTF_KEYUP, None)


def main():
    exe = sys.argv[1]
    process = subprocess.Popen(
        [exe, "tray"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
    )
    try:
        tray = wait_window("ChubLiteTray", "chub-lite")
        assert tray, "托盘窗口未创建"
        time.sleep(1.0)
        print("PASS 托盘窗口已创建")

        panel = user32.FindWindowW("ChubLitePanel", None)
        assert not panel, "面板不应在启动时存在"

        user32.PostMessageW(tray, WM_APP_TRAY, 0, WM_LBUTTONUP)
        panel = wait_window("ChubLitePanel", None)
        assert panel, "左键未打开状态面板"
        text = read_edit_text(panel)
        assert "EQ" in text and "音量" in text, "面板状态文本异常: %r" % text[:80]
        print("PASS 左键打开面板，状态文本正常")

        slider = user32.FindWindowExW(panel, None, "msctls_trackbar32", None)
        assert slider, "音量滑条未创建"
        volume_label = read_control_text(panel, "Static")
        assert "音量" in volume_label and "%" in volume_label, "音量标签异常: %r" % volume_label
        match = re.search(r"(\d+)%", volume_label)
        assert match, "无法从标签读取音量: %r" % volume_label
        volume = int(match.group(1))
        user32.SendMessageW(slider, TBM_SETPOS, 1, volume)
        user32.PostMessageW(panel, WM_HSCROLL, 0, 8)
        time.sleep(1.0)
        assert process.poll() is None, "滑条调节导致进程退出"
        assert "音量" in read_control_text(panel, "Static"), "滑条调节后标签丢失"
        print("PASS 音量滑条存在并显示当前音量 %d%%" % volume)

        for command, label in [
            (1100, "EQ 0"),
            (1201, "灯效 1"),
            (1301, "RGB 开"),
            (1500, "USB 通道"),
        ]:
            user32.PostMessageW(tray, WM_COMMAND, command, 0)
            time.sleep(0.35)
            assert process.poll() is None, "菜单命令 %s 导致进程退出" % label
        print("PASS 菜单命令 EQ/灯效/RGB/通道 执行后进程存活")

        for command in (1302, 1301):
            user32.PostMessageW(tray, WM_COMMAND, command, 0)
            time.sleep(1.5)
            assert process.poll() is None, "RGB 切换命令 %d 导致进程退出" % command
        print("PASS RGB 关闭再打开，进程存活")

        user32.PostMessageW(panel, WM_COMMAND, 201, 0)
        time.sleep(0.3)
        assert "EQ" in read_edit_text(panel), "刷新按钮未更新面板"
        print("PASS 面板刷新按钮可用")

        user32.PostMessageW(tray, WM_APP_TRAY, 0, WM_RBUTTONUP)
        menu = wait_window("#32768", None, 4.0)
        assert menu, "右键菜单窗口未出现"
        print("PASS 右键菜单已弹出")
        press_key(VK_ESCAPE)
        time.sleep(0.4)
        user32.PostMessageW(tray, WM_CANCELMODE, 0, 0)
        time.sleep(0.3)
        assert not user32.IsWindow(menu), "右键菜单未关闭"
        assert process.poll() is None, "右键菜单导致进程退出"
        print("PASS 右键菜单已关闭，进程存活")

        user32.PostMessageW(panel, WM_CLOSE, 0, 0)
        time.sleep(0.3)
        assert not user32.IsWindow(panel), "面板未关闭"
        print("PASS 面板 WM_CLOSE 正常")

        user32.PostMessageW(tray, WM_COMMAND, 1001, 0)
        panel = wait_window("ChubLitePanel", None)
        assert panel, "菜单命令未重新打开面板"
        print("PASS WM_COMMAND 1001 重新打开面板")

        user32.PostMessageW(tray, WM_COMMAND, 1099, 0)
        try:
            process.wait(timeout=12)
            print("PASS 退出命令正常结束进程")
        except subprocess.TimeoutExpired:
            print("FAIL 退出命令未结束进程")
            return 1
        return 0
    finally:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=2)
            except subprocess.TimeoutExpired:
                process.kill()


if __name__ == "__main__":
    raise SystemExit(main())
