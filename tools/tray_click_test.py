"""Drive the Rust tray with Win32 messages to verify the panel and menu.

WARNING: this is a hardware-in-the-loop smoke test. It briefly toggles the
speaker RGB light (off, then back on) and may commit the current volume through
the slider. Run it only when the speaker is connected and that is acceptable.
It never toggles the Windows autostart entry; it only compares the checkbox
state with the existing registry value.
"""

import ctypes
import subprocess
import sys
import time
from ctypes import wintypes

try:
    import winreg
except ImportError:  # pragma: no cover - only used on Windows
    winreg = None

user32 = ctypes.WinDLL("user32", use_last_error=True)

try:
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
except (AttributeError, OSError):
    user32.SetProcessDPIAware()

WM_COMMAND = 0x0111
WM_CLOSE = 0x0010
WM_GETTEXT = 0x000D
WM_CANCELMODE = 0x001F
WM_APP_TRAY = 0x8001
WM_HSCROLL = 0x0114
WM_LBUTTONUP = 0x0202
WM_RBUTTONUP = 0x0205
BM_GETCHECK = 0x00F0
TBM_SETPOS = 0x0405
TBM_GETPOS = 0x0400
VK_ESCAPE = 0x1B
KEYEVENTF_KEYUP = 0x0002


class RECT(ctypes.Structure):
    _fields_ = [
        ("left", wintypes.LONG),
        ("top", wintypes.LONG),
        ("right", wintypes.LONG),
        ("bottom", wintypes.LONG),
    ]


user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.FindWindowW.restype = wintypes.HWND
user32.FindWindowExW.argtypes = [
    wintypes.HWND,
    wintypes.HWND,
    wintypes.LPCWSTR,
    wintypes.LPCWSTR,
]
user32.FindWindowExW.restype = wintypes.HWND
user32.PostMessageW.argtypes = [
    wintypes.HWND,
    wintypes.UINT,
    wintypes.WPARAM,
    wintypes.LPARAM,
]
user32.SendMessageW.argtypes = [
    wintypes.HWND,
    wintypes.UINT,
    wintypes.WPARAM,
    wintypes.LPARAM,
]
user32.SendMessageW.restype = ctypes.c_ssize_t
user32.IsWindow.argtypes = [wintypes.HWND]
user32.GetClientRect.argtypes = [wintypes.HWND, ctypes.POINTER(RECT)]
user32.GetClientRect.restype = wintypes.BOOL
user32.GetDpiForSystem.restype = wintypes.UINT
user32.IsWindowVisible.argtypes = [wintypes.HWND]
user32.IsWindowEnabled.argtypes = [wintypes.HWND]
user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user32.GetWindowThreadProcessId.restype = wintypes.DWORD
user32.keybd_event.argtypes = [wintypes.BYTE, wintypes.BYTE, wintypes.DWORD, ctypes.c_void_p]


def find_window_for_process(class_name, title, pid):
    """Find a top-level window owned by our test process, ignoring other trays."""
    child = None
    while True:
        hwnd = user32.FindWindowExW(None, child, class_name, title)
        if not hwnd:
            return None
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid:
            return hwnd
        child = hwnd


def wait_window(class_name, title=None, timeout=3.0, pid=None):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if pid is None:
            hwnd = user32.FindWindowW(class_name, title)
        else:
            hwnd = find_window_for_process(class_name, title, pid)
        if hwnd:
            return hwnd
        time.sleep(0.05)
    return None


def wait_gone(hwnd, timeout=2.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if not user32.IsWindow(hwnd):
            return True
        time.sleep(0.05)
    return not user32.IsWindow(hwnd)


def read_window_text(hwnd):
    buffer = ctypes.create_unicode_buffer(512)
    user32.SendMessageW(hwnd, WM_GETTEXT, 512, ctypes.addressof(buffer))
    return buffer.value


def child_windows(parent, class_name):
    children = []
    child = None
    while True:
        child = user32.FindWindowExW(parent, child, class_name, None)
        if not child:
            return children
        children.append(child)


def press_key(vk):
    user32.keybd_event(vk, 0, 0, None)
    user32.keybd_event(vk, 0, KEYEVENTF_KEYUP, None)


def autostart_registry_enabled():
    if winreg is None:
        return None
    try:
        with winreg.OpenKey(
            winreg.HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            0,
            winreg.KEY_QUERY_VALUE,
        ) as key:
            value, kind = winreg.QueryValueEx(key, "chub-lite")
            return bool(kind == winreg.REG_SZ and value.strip())
    except FileNotFoundError:
        return False


def main():
    exe = sys.argv[1]
    process = subprocess.Popen(
        [exe, "tray"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
    )
    try:
        tray = wait_window("ChubLiteTray", "chub-lite", pid=process.pid)
        assert tray, "托盘窗口未创建"
        time.sleep(1.0)
        print("PASS 托盘窗口已创建")

        assert not find_window_for_process("ChubLitePanel", None, process.pid), "面板不应在启动时存在"

        user32.PostMessageW(tray, WM_APP_TRAY, 0, WM_LBUTTONUP)
        panel = wait_window("ChubLitePanel", None, pid=process.pid)
        assert panel, "左键未打开状态面板"
        time.sleep(1.0)
        assert process.poll() is None, "打开面板导致进程退出"
        print("PASS 左键打开状态面板")

        dpi = user32.GetDpiForSystem() or 96
        client = RECT()
        assert user32.GetClientRect(panel, ctypes.byref(client))
        expected_width = int(500 * dpi / 96 + 0.5)
        expected_height = int(450 * dpi / 96 + 0.5)
        actual_width = client.right - client.left
        actual_height = client.bottom - client.top
        assert actual_width == expected_width and actual_height == expected_height, (
            "面板客户区尺寸异常: %dx%d，期望 %dx%d (DPI %d)"
            % (actual_width, actual_height, expected_width, expected_height, dpi)
        )
        print("PASS 面板客户区按 DPI 缩放: %dx%d (DPI %d)" % (actual_width, actual_height, dpi))

        assert not user32.FindWindowExW(panel, None, "Edit", None), "旧的多行 Edit 仍存在"
        print("PASS 旧状态文本框已移除，改为自绘面板")

        slider = user32.FindWindowExW(panel, None, "msctls_trackbar32", None)
        assert slider, "音量滑条未创建"
        buttons = child_windows(panel, "Button")
        labels = [read_window_text(button) for button in buttons]
        for expected in ("刷新", "退出", "开机时自动启动"):
            assert expected in labels, "缺少控件 %r，实际: %r" % (expected, labels)
        print("PASS 滑条、刷新/退出按钮和开机自启复选框已创建")

        if winreg is not None:
            check = user32.SendMessageW(buttons[labels.index("开机时自动启动")], BM_GETCHECK, 0, 0)
            expected_check = 1 if autostart_registry_enabled() else 0
            assert check == expected_check, "自启复选框与注册表不一致: %r != %r" % (
                check,
                expected_check,
            )
            print("PASS 开机自启复选框与注册表状态一致")

        volume = user32.SendMessageW(slider, TBM_GETPOS, 0, 0)
        assert 0 <= volume <= 100, "滑条位置异常: %r" % volume
        user32.SendMessageW(slider, TBM_SETPOS, 1, volume)
        user32.PostMessageW(panel, WM_HSCROLL, 0, 8)
        time.sleep(1.6)
        assert process.poll() is None, "滑条调节导致进程退出"
        assert user32.IsWindow(panel), "滑条调节后面板消失"
        print("PASS 音量滑条防抖写入后进程与面板存活（当前 %d%%）" % volume)

        for command, label, pause in [
            (1100, "EQ 0", 0.5),
            (1201, "灯效 1", 0.5),
            (1301, "RGB 开", 1.5),
            (1500, "USB 通道", 0.5),
        ]:
            user32.PostMessageW(tray, WM_COMMAND, command, 0)
            time.sleep(pause)
            assert process.poll() is None, "菜单命令 %s 导致进程退出" % label
        print("PASS 菜单命令 EQ/灯效/RGB/通道 执行后进程存活")

        for command in (1302, 1301):
            user32.PostMessageW(tray, WM_COMMAND, command, 0)
            time.sleep(1.8)
            assert process.poll() is None, "RGB 切换命令 %d 导致进程退出" % command
        print("PASS RGB 关闭再打开，进程存活")

        user32.PostMessageW(panel, WM_COMMAND, 201, 0)
        time.sleep(1.0)
        assert process.poll() is None and user32.IsWindow(panel), "面板刷新失败"
        print("PASS 面板刷新按钮可用")

        user32.PostMessageW(tray, WM_APP_TRAY, 0, WM_RBUTTONUP)
        menu = wait_window("#32768", None, 4.0, pid=process.pid)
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
        assert wait_gone(panel), "面板 WM_CLOSE 后仍存在"
        print("PASS 面板 WM_CLOSE 正常")

        user32.PostMessageW(tray, WM_COMMAND, 1001, 0)
        panel = wait_window("ChubLitePanel", None, pid=process.pid)
        assert panel, "菜单命令未重新打开面板"
        time.sleep(1.0)
        assert process.poll() is None, "重新打开面板导致进程退出"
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
