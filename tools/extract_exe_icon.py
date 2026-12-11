"""Extract the 256px icon from an exe and save it as PNG for inspection."""

import ctypes
from ctypes import wintypes

from PIL import Image

user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", wintypes.DWORD),
        ("biWidth", wintypes.LONG),
        ("biHeight", wintypes.LONG),
        ("biPlanes", wintypes.WORD),
        ("biBitCount", wintypes.WORD),
        ("biCompression", wintypes.DWORD),
        ("biSizeImage", wintypes.DWORD),
        ("biXPelsPerMeter", wintypes.LONG),
        ("biYPelsPerMeter", wintypes.LONG),
        ("biClrUsed", wintypes.DWORD),
        ("biClrImportant", wintypes.DWORD),
    ]


class BITMAPINFO(ctypes.Structure):
    _fields_ = [("bmiHeader", BITMAPINFOHEADER), ("bmiColors", wintypes.DWORD * 3)]


def main():
    exe = r"C:\Users\yd_xf\WorkBuddy\2026-12-11-20-55-31\chub-lite-rs\target\release\chub-lite.exe"
    out = r"C:\Users\yd_xf\WorkBuddy\2026-12-11-20-55-31\tools\exe-icon.png"
    size = 256
    icon = wintypes.HICON()
    user32.PrivateExtractIconsW.argtypes = [
        wintypes.LPCWSTR, ctypes.c_int, ctypes.c_int, ctypes.c_int,
        ctypes.POINTER(wintypes.HICON), ctypes.POINTER(wintypes.UINT),
        wintypes.UINT, wintypes.UINT,
    ]
    count = user32.PrivateExtractIconsW(exe, 0, size, size, ctypes.byref(icon), None, 1, 0)
    print("icons", count, "handle", icon.value)
    if not icon.value:
        raise SystemExit("no icon")
    dc = gdi32.CreateCompatibleDC(None)
    info = BITMAPINFO()
    info.bmiHeader.biSize = ctypes.sizeof(BITMAPINFOHEADER)
    info.bmiHeader.biWidth = size
    info.bmiHeader.biHeight = -size
    info.bmiHeader.biPlanes = 1
    info.bmiHeader.biBitCount = 32
    bits = ctypes.c_void_p()
    bitmap = gdi32.CreateDIBSection(dc, ctypes.byref(info), 0, ctypes.byref(bits), None, 0)
    gdi32.SelectObject(dc, bitmap)
    user32.DrawIconEx(dc, 0, 0, icon, size, size, 0, None, 3)
    buffer = ctypes.string_at(bits, size * size * 4)
    image = Image.frombuffer("RGBA", (size, size), buffer, "raw", "BGRA", 0, 1)
    image.save(out)
    print(out)


if __name__ == "__main__":
    main()
