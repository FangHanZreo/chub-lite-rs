//! Win32 system tray for chub-lite, implemented with raw FFI.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::ptr;
use std::time::{Duration, Instant};

use chub_hid::Device;
use chub_protocol::{
    eq_name, light_effect_name, set_command, volume_to_raw, CMD_CHANNEL, CMD_EQ_INDEX,
    CMD_LIGHT_EFFECT, CMD_MIX_CHANNEL, CMD_RGB, CMD_VOLUME, Status,
};

type Hwnd = *mut core::ffi::c_void;
type Hmenu = *mut core::ffi::c_void;
type Hicon = *mut core::ffi::c_void;
type Hfont = *mut core::ffi::c_void;
type Hcursor = *mut core::ffi::c_void;
type Hbrush = *mut core::ffi::c_void;
type Hinstance = *mut core::ffi::c_void;
type Hdevnotify = *mut core::ffi::c_void;
type Hkey = *mut core::ffi::c_void;

const WM_COMMAND: u32 = 0x0111;
const WM_CLOSE: u32 = 0x0010;
const WM_DESTROY: u32 = 0x0002;
const WM_DEVICECHANGE: u32 = 0x0219;
const WM_SETTEXT: u32 = 0x000C;
const WM_SETFONT: u32 = 0x0030;
const WM_SETICON: u32 = 0x0080;
const WM_HSCROLL: u32 = 0x0114;
const WM_TIMER: u32 = 0x0113;
const WM_APP_TRAY: u32 = 0x8001;
const TIMER_VOLUME: usize = 1;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;

const DBT_DEVICEARRIVAL: u32 = 0x8000;
const DBT_DEVICEREMOVECOMPLETE: u32 = 0x8004;
const DBT_DEVTYP_DEVICEINTERFACE: u32 = 0x00000005;
const DEVICE_NOTIFY_WINDOW_HANDLE: u32 = 0;

const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x00000001;
const NIF_ICON: u32 = 0x00000002;
const NIF_TIP: u32 = 0x00000004;

const MF_STRING: u32 = 0x00000000;
const MF_POPUP: u32 = 0x00000010;
const MF_SEPARATOR: u32 = 0x00000800;
const MF_GRAYED: u32 = 0x00000001;
const TPM_LEFTALIGN: u32 = 0x0000;
const TPM_RIGHTBUTTON: u32 = 0x0002;
const TBS_AUTOTICKS: u32 = 0x0001;
const TBM_SETRANGE: u32 = 0x0406;
const TBM_SETPOS: u32 = 0x0405;
const TBM_GETPOS: u32 = 0x0400;
const TBM_SETTICFREQ: u32 = 0x0414;

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF0000;
const WS_CHILD: u32 = 0x40000000;
const WS_VISIBLE: u32 = 0x10000000;
const WS_VSCROLL: u32 = 0x00200000;
const ES_MULTILINE: u32 = 0x0004;
const ES_READONLY: u32 = 0x0800;
const IDI_APPLICATION: usize = 32512;
const IDC_ARROW: usize = 32512;
const GWLP_USERDATA: i32 = -21;
const PM_REMOVE: u32 = 0x0001;

const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;
const KEY_SET_VALUE: u32 = 0x0002;
const REG_SZ: u32 = 1;
const HKEY_CURRENT_USER: Hkey = 0x80000001usize as Hkey;

const HID_GUID: Guid = Guid {
    data1: 0x4D1E55B2,
    data2: 0xF16F,
    data3: 0x11CF,
    data4: [0x88, 0xCB, 0x00, 0x11, 0x11, 0x00, 0x30, 0x30],
};

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt: Point,
}

type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

#[repr(C)]
struct WndClassW {
    style: u32,
    lpfn_wnd_proc: WndProc,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Hinstance,
    h_icon: Hicon,
    h_cursor: Hcursor,
    hbr_background: Hbrush,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
}

#[repr(C)]
struct NotifyIconDataW {
    cb_size: u32,
    hwnd: Hwnd,
    u_id: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: Hicon,
    sz_tip: [u16; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [u16; 256],
    u_timeout_or_version: u32,
    sz_info_title: [u16; 64],
    dw_info_flags: u32,
    guid_item: Guid,
    h_balloon_icon: Hicon,
}

impl Default for NotifyIconDataW {
    fn default() -> Self {
        NotifyIconDataW {
            cb_size: 0,
            hwnd: ptr::null_mut(),
            u_id: 0,
            u_flags: 0,
            u_callback_message: 0,
            h_icon: ptr::null_mut(),
            sz_tip: [0; 128],
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_timeout_or_version: 0,
            sz_info_title: [0; 64],
            dw_info_flags: 0,
            guid_item: Guid {
                data1: 0,
                data2: 0,
                data3: 0,
                data4: [0; 8],
            },
            h_balloon_icon: ptr::null_mut(),
        }
    }
}

#[repr(C)]
struct DevBroadcastDeviceInterfaceW {
    dbcc_size: u32,
    dbcc_devicetype: u32,
    dbcc_reserved: u32,
    dbcc_classguid: Guid,
    dbcc_name: [u16; 1],
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> Hfont;
    fn GetStockObject(object: i32) -> Hfont;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Hmenu,
        instance: Hinstance,
        param: *mut core::ffi::c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostQuitMessage(code: i32);
    fn CreatePopupMenu() -> Hmenu;
    fn AppendMenuW(menu: Hmenu, flags: u32, item: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(
        menu: Hmenu,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: Hwnd,
        rect: *const core::ffi::c_void,
    ) -> i32;
    fn DestroyMenu(menu: Hmenu) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn LoadIconW(instance: Hinstance, name: *const u16) -> Hicon;
    fn LoadCursorW(instance: Hinstance, name: *const u16) -> Hcursor;
    fn GetDpiForSystem() -> u32;
    fn SendMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn SetTimer(
        hwnd: Hwnd,
        id: usize,
        elapse: u32,
        timer_proc: *const core::ffi::c_void,
    ) -> usize;
    fn KillTimer(hwnd: Hwnd, id: usize) -> i32;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn RegisterDeviceNotificationW(
        recipient: Hwnd,
        filter: *mut core::ffi::c_void,
        flags: u32,
    ) -> Hdevnotify;
    fn UnregisterDeviceNotification(handle: Hdevnotify) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(message: u32, data: *const NotifyIconDataW) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Hinstance;
    fn GetLastError() -> u32;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(
        key: Hkey,
        sub_key: *const u16,
        options: u32,
        desired: u32,
        result: *mut Hkey,
    ) -> i32;
    fn RegSetValueExW(
        key: Hkey,
        value_name: *const u16,
        reserved: u32,
        kind: u32,
        data: *const u8,
        data_len: u32,
    ) -> i32;
    fn RegDeleteValueW(key: Hkey, value_name: *const u16) -> i32;
    fn RegCloseKey(key: Hkey) -> i32;
}

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(std::iter::once(0)).collect()
}

fn copy_wide(destination: &mut [u16], value: &str) {
    for (index, unit) in value.encode_utf16().take(destination.len() - 1).enumerate() {
        destination[index] = unit;
    }
    destination[destination.len() - 1] = 0;
}

fn last_error() -> io::Error {
    io::Error::from_raw_os_error(unsafe { GetLastError() } as i32)
}

struct TrayApp {
    hwnd: Hwnd,
    panel: Hwnd,
    status_edit: Hwnd,
    volume_slider: Hwnd,
    volume_label: Hwnd,
    last_rgb: Option<Instant>,
    speaker: Option<Device>,
    notify: Hdevnotify,
    icon: Hicon,
    font: Hfont,
    scale: f32,
    instance: Hinstance,
}

impl TrayApp {
    fn new() -> io::Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(ptr::null());
            if instance.is_null() {
                return Err(last_error());
            }
            let mut icon = LoadIconW(instance, 1usize as *const u16);
            if icon.is_null() {
                icon = LoadIconW(ptr::null_mut(), IDI_APPLICATION as *const u16);
            }
            let dpi = GetDpiForSystem().max(96);
            let face = wide("Microsoft YaHei UI");
            let mut font = CreateFontW(
                -((10 * dpi as i32 + 36) / 72),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                face.as_ptr(),
            );
            if font.is_null() {
                font = GetStockObject(17);
            }
            Ok(TrayApp {
                hwnd: ptr::null_mut(),
                panel: ptr::null_mut(),
                status_edit: ptr::null_mut(),
                volume_slider: ptr::null_mut(),
                volume_label: ptr::null_mut(),
                last_rgb: None,
                speaker: None,
                notify: ptr::null_mut(),
                icon,
                font,
                scale: dpi as f32 / 96.0,
                instance,
            })
        }
    }

    fn px(&self, value: i32) -> i32 {
        (value as f32 * self.scale).round() as i32
    }

    unsafe fn register_class(&self, name: &str) -> io::Result<()> {
        let cursor = LoadCursorW(ptr::null_mut(), IDC_ARROW as *const u16);
        let class_name = wide(name);
        let class = WndClassW {
            style: 0,
            lpfn_wnd_proc: wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: self.instance,
            h_icon: self.icon,
            h_cursor: cursor,
            hbr_background: 6usize as Hbrush,
            lpsz_menu_name: ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
        };
        if RegisterClassW(&class) == 0 {
            let error = GetLastError();
            if error != ERROR_CLASS_ALREADY_EXISTS {
                return Err(io::Error::from_raw_os_error(error as i32));
            }
        }
        Ok(())
    }

    fn start(&mut self) -> io::Result<()> {
        unsafe {
            self.register_class("ChubLiteTray")?;
            self.register_class("ChubLitePanel")?;
            let class = wide("ChubLiteTray");
            let title = wide("chub-lite");
            self.hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                self.instance,
                ptr::null_mut(),
            );
            if self.hwnd.is_null() {
                return Err(last_error());
            }
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, self as *mut TrayApp as isize);

            let mut data = NotifyIconDataW::default();
            data.cb_size = std::mem::size_of::<NotifyIconDataW>() as u32;
            data.hwnd = self.hwnd;
            data.u_id = 1;
            data.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            data.u_callback_message = WM_APP_TRAY;
            data.h_icon = self.icon;
            copy_wide(&mut data.sz_tip, "chub-lite");
            if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
                return Err(last_error());
            }

            let mut filter = DevBroadcastDeviceInterfaceW {
                dbcc_size: std::mem::size_of::<DevBroadcastDeviceInterfaceW>() as u32,
                dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE,
                dbcc_reserved: 0,
                dbcc_classguid: HID_GUID,
                dbcc_name: [0],
            };
            self.notify = RegisterDeviceNotificationW(
                self.hwnd,
                &mut filter as *mut _ as *mut core::ffi::c_void,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            );

            let _ = self.ensure_speaker();
            self.set_tip("chub-lite: 就绪");
            Ok(())
        }
    }

    fn stop(&mut self) {
        unsafe {
            if !self.notify.is_null() {
                UnregisterDeviceNotification(self.notify);
                self.notify = ptr::null_mut();
            }
            if !self.hwnd.is_null() {
                let mut data = NotifyIconDataW::default();
                data.cb_size = std::mem::size_of::<NotifyIconDataW>() as u32;
                data.hwnd = self.hwnd;
                data.u_id = 1;
                Shell_NotifyIconW(NIM_DELETE, &data);
                self.hwnd = ptr::null_mut();
            }
        }
    }

    fn ensure_speaker(&mut self) -> io::Result<&mut Device> {
        if self.speaker.is_none() {
            self.speaker = Some(Device::open_first()?);
        }
        Ok(self.speaker.as_mut().expect("speaker"))
    }

    fn read_device_status(&mut self) -> io::Result<Status> {
        for attempt in 0..3 {
            match self.ensure_speaker().and_then(|device| device.status()) {
                Ok(status) => return Ok(status),
                Err(error) => {
                    if attempt < 2 {
                        self.speaker = None;
                        std::thread::sleep(Duration::from_millis(800));
                    } else {
                        return Err(error);
                    }
                }
            }
        }
        unreachable!()
    }

    fn read_status(&mut self) -> (String, Option<Status>) {
        match self.read_device_status() {
            Ok(status) => (status.describe(), Some(status)),
            Err(error) => (format!("音箱未连接或读取失败:\n{error}"), None),
        }
    }

    fn set_volume_ui(&mut self, volume: u8) {
        let volume = volume.min(100);
        if !self.volume_slider.is_null() {
            unsafe {
                SendMessageW(
                    self.volume_slider,
                    TBM_SETPOS,
                    1,
                    volume as isize,
                );
            }
        }
        if !self.volume_label.is_null() {
            let text = wide(&format!("音量 {volume}%"));
            unsafe {
                SendMessageW(
                    self.volume_label,
                    WM_SETTEXT,
                    0,
                    text.as_ptr() as isize,
                );
            }
        }
    }

    fn set_tip(&self, text: &str) {
        if self.hwnd.is_null() {
            return;
        }
        unsafe {
            let mut data = NotifyIconDataW::default();
            data.cb_size = std::mem::size_of::<NotifyIconDataW>() as u32;
            data.hwnd = self.hwnd;
            data.u_id = 1;
            data.u_flags = NIF_TIP;
            copy_wide(&mut data.sz_tip, text);
            Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }

    fn show_panel(&mut self) {
        unsafe {
            if !self.panel.is_null() {
                ShowWindow(self.panel, 5);
                SetForegroundWindow(self.panel);
                self.refresh_panel();
                return;
            }
            let class = wide("ChubLitePanel");
            let title = wide("chub-lite 状态");
            self.panel = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                self.px(180),
                self.px(160),
                self.px(470),
                self.px(350),
                ptr::null_mut(),
                ptr::null_mut(),
                self.instance,
                ptr::null_mut(),
            );
            if self.panel.is_null() {
                return;
            }
            SetWindowLongPtrW(self.panel, GWLP_USERDATA, self as *mut TrayApp as isize);
            SendMessageW(self.panel, WM_SETICON, 0, self.icon as isize);
            SendMessageW(self.panel, WM_SETICON, 1, self.icon as isize);

            let edit_class = wide("Edit");
            self.status_edit = CreateWindowExW(
                0x00000200,
                edit_class.as_ptr(),
                ptr::null(),
                WS_CHILD | WS_VISIBLE | ES_MULTILINE | ES_READONLY | WS_VSCROLL,
                self.px(12),
                self.px(12),
                self.px(430),
                self.px(195),
                self.panel,
                ptr::null_mut(),
                self.instance,
                ptr::null_mut(),
            );
            let static_class = wide("Static");
            let volume_text = wide("音量 0%");
            self.volume_label = CreateWindowExW(
                0,
                static_class.as_ptr(),
                volume_text.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                self.px(12),
                self.px(212),
                self.px(100),
                self.px(22),
                self.panel,
                ptr::null_mut(),
                self.instance,
                ptr::null_mut(),
            );
            let track_class = wide("msctls_trackbar32");
            self.volume_slider = CreateWindowExW(
                0,
                track_class.as_ptr(),
                ptr::null(),
                WS_CHILD | WS_VISIBLE | TBS_AUTOTICKS,
                self.px(120),
                self.px(206),
                self.px(330),
                self.px(34),
                self.panel,
                301usize as Hmenu,
                self.instance,
                ptr::null_mut(),
            );
            SendMessageW(self.volume_slider, TBM_SETRANGE, 1, (100isize) << 16);
            SendMessageW(self.volume_slider, TBM_SETTICFREQ, 10, 0);

            let button_class = wide("Button");
            let refresh = wide("刷新");
            let refresh_button = CreateWindowExW(
                0,
                button_class.as_ptr(),
                refresh.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                self.px(12),
                self.px(270),
                self.px(90),
                self.px(28),
                self.panel,
                201usize as Hmenu,
                self.instance,
                ptr::null_mut(),
            );
            let quit = wide("退出");
            let quit_button = CreateWindowExW(
                0,
                button_class.as_ptr(),
                quit.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                self.px(112),
                self.px(270),
                self.px(90),
                self.px(28),
                self.panel,
                202usize as Hmenu,
                self.instance,
                ptr::null_mut(),
            );
            for control in [
                self.status_edit,
                self.volume_label,
                self.volume_slider,
                refresh_button,
                quit_button,
            ] {
                if !control.is_null() {
                    SendMessageW(control, WM_SETFONT, self.font as usize, 1);
                }
            }
            ShowWindow(self.panel, 5);
            SetForegroundWindow(self.panel);
            self.refresh_panel();
        }
    }

    fn refresh_panel(&mut self) {
        if self.status_edit.is_null() {
            return;
        }
        let (text, status) = self.read_status();
        let display_text = text.replace('\n', "\r\n");
        let wide_text = wide(&display_text);
        unsafe {
            SendMessageW(
                self.status_edit,
                WM_SETTEXT,
                0,
                wide_text.as_ptr() as isize,
            );
        }
        if let Some(volume) = status.as_ref().and_then(|value| value.volume()) {
            self.set_volume_ui(volume);
        }
        let first = text.lines().next().unwrap_or("chub-lite");
        self.set_tip(&format!("chub-lite: {first}"));
    }

    fn append(menu: Hmenu, flags: u32, id: usize, text: &str) {
        let wide_text = wide(text);
        unsafe {
            AppendMenuW(menu, flags, id, wide_text.as_ptr());
        }
    }

    fn popup_menu(&mut self) {
        unsafe {
            let menu = CreatePopupMenu();
            Self::append(menu, MF_STRING, 1001, "状态面板");
            Self::append(menu, MF_SEPARATOR, 0, "");

            let eq = CreatePopupMenu();
            for index in 0..5u8 {
                Self::append(eq, MF_STRING, 1100 + index as usize, eq_name(index));
            }
            Self::append(menu, MF_POPUP, eq as usize, "音效");

            let light = CreatePopupMenu();
            for index in 1..=6u8 {
                Self::append(
                    light,
                    MF_STRING,
                    1200 + index as usize,
                    light_effect_name(index),
                );
            }
            Self::append(menu, MF_POPUP, light as usize, "灯效");

            let rgb = self.ensure_speaker().ok().and_then(|device| {
                device.status().ok().and_then(|status| status.rgb())
            });
            let (rgb_label, rgb_id, rgb_disabled) = rgb_menu_action(rgb);
            Self::append(
                menu,
                MF_STRING | if rgb_disabled { MF_GRAYED } else { 0 },
                rgb_id,
                rgb_label,
            );
            Self::append(menu, MF_STRING, 1401, "音量 +5");
            Self::append(menu, MF_STRING, 1402, "音量 -5");

            let channel = CreatePopupMenu();
            for (index, name) in ["USB", "蓝牙", "AUX", "混合"].iter().enumerate() {
                Self::append(channel, MF_STRING, 1500 + index, name);
            }
            Self::append(menu, MF_POPUP, channel as usize, "输入通道");

            Self::append(menu, MF_SEPARATOR, 0, "");
            Self::append(menu, MF_STRING, 1099, "退出");

            let mut point = Point::default();
            GetCursorPos(&mut point);
            SetForegroundWindow(self.hwnd);
            TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                self.hwnd,
                ptr::null(),
            );
            DestroyMenu(menu);
            self.refresh_panel();
        }
    }

    fn run_command(&mut self, command: usize) {
        if command == 1301 || command == 1302 {
            if let Some(last) = self.last_rgb {
                if last.elapsed() < Duration::from_secs(1) {
                    self.set_tip("RGB 操作过快，已忽略");
                    return;
                }
            }
            self.last_rgb = Some(Instant::now());
        }
        let result = (|| -> io::Result<()> {
            let device = self.ensure_speaker()?;
            match command {
                1100..=1104 => {
                    device.write_command(&set_command(CMD_EQ_INDEX, (command - 1100) as u8))?;
                }
                1201..=1206 => {
                    device.write_command(&set_command(
                        CMD_LIGHT_EFFECT,
                        (command - 1200) as u8,
                    ))?;
                }
                1301 | 1302 => {
                    let target = command == 1301;
                    let before = device.status()?;
                    if before.rgb() != Some(target) {
                        device.write_command(&set_command(CMD_RGB, if target { 1 } else { 0 }))?;
                    }
                }
                1401 | 1402 => {
                    let status = device.status()?;
                    let current = status.volume().unwrap_or(0) as i16;
                    let delta = if command == 1401 { 5 } else { -5 };
                    let target = (current + delta).clamp(0, 100) as u8;
                    device.write_command(&set_command(CMD_VOLUME, volume_to_raw(target)))?;
                }
                1500..=1503 => {
                    let index = command - 1500;
                    if index == 3 {
                        device.write_command(&set_command(CMD_MIX_CHANNEL, 1))?;
                    } else {
                        device.write_command(&set_command(CMD_CHANNEL, index as u8))?;
                    }
                }
                _ => {}
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                if command == 1301 || command == 1302 {
                    std::thread::sleep(Duration::from_millis(1200));
                }
                self.refresh_panel();
            }
            Err(error) => self.set_tip(&format!("操作失败: {error}")),
        }
    }

    fn apply_volume(&mut self, volume: u8) {
        let result = (|| -> io::Result<Status> {
            let device = self.ensure_speaker()?;
            device.write_command(&set_command(CMD_VOLUME, volume_to_raw(volume)))?;
            device.status()
        })();
        match result {
            Ok(status) => {
                if let Some(actual) = status.volume() {
                    self.set_volume_ui(actual);
                }
                self.set_tip(&format!("chub-lite: 音量 {}%", status.volume().unwrap_or(volume)));
            }
            Err(error) => self.set_tip(&format!("音量设置失败: {error}")),
        }
    }

    fn on_device_change(&mut self, event: u32) {
        if event == DBT_DEVICEARRIVAL {
            self.speaker = None;
            if self.ensure_speaker().is_ok() {
                self.set_tip("chub-lite: 音箱已连接");
            } else {
                self.set_tip("chub-lite: 设备尚未就绪");
            }
        } else if event == DBT_DEVICEREMOVECOMPLETE {
            self.speaker = None;
            self.set_tip("chub-lite: 音箱已断开");
        }
    }

    fn smoke(&mut self) -> io::Result<()> {
        self.start()?;
        let start = Instant::now();
        let mut message = Msg::default();
        while start.elapsed() < Duration::from_secs(1) {
            unsafe {
                while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) > 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.stop();
        Ok(())
    }
}

unsafe extern "system" fn wnd_proc(hwnd: Hwnd, message: u32, wparam: usize, lparam: isize) -> isize {
    let app_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayApp;
    if app_ptr.is_null() {
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    let app = &mut *app_ptr;
    match message {
        WM_APP_TRAY => {
            let event = (lparam as u32) & 0xFFFF;
            if event == WM_LBUTTONUP {
                app.show_panel();
            } else if event == WM_RBUTTONUP {
                app.popup_menu();
            }
            0
        }
        WM_COMMAND => {
            let command = wparam & 0xFFFF;
            match command {
                1001 => app.show_panel(),
                201 => app.refresh_panel(),
                202 | 1099 => PostQuitMessage(0),
                other => app.run_command(other),
            }
            0
        }
        WM_HSCROLL => {
            if !app.volume_slider.is_null() {
                let volume =
                    SendMessageW(app.volume_slider, TBM_GETPOS, 0, 0).max(0).min(100) as u8;
                app.set_volume_ui(volume);
                SetTimer(app.panel, TIMER_VOLUME, 350, ptr::null());
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_VOLUME && !app.volume_slider.is_null() {
                KillTimer(app.panel, TIMER_VOLUME);
                let volume =
                    SendMessageW(app.volume_slider, TBM_GETPOS, 0, 0).max(0).min(100) as u8;
                app.apply_volume(volume);
            }
            0
        }
        WM_DEVICECHANGE => {
            app.on_device_change(wparam as u32);
            0
        }
        WM_CLOSE => {
            if hwnd == app.panel {
                DestroyWindow(app.panel);
                app.panel = ptr::null_mut();
                app.status_edit = ptr::null_mut();
                app.volume_slider = ptr::null_mut();
                app.volume_label = ptr::null_mut();
            }
            0
        }
        WM_DESTROY => {
            if hwnd == app.hwnd {
                PostQuitMessage(0);
            } else if hwnd == app.panel {
                app.panel = ptr::null_mut();
                app.status_edit = ptr::null_mut();
                app.volume_slider = ptr::null_mut();
                app.volume_label = ptr::null_mut();
            }
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn rgb_menu_action(rgb: Option<bool>) -> (&'static str, usize, bool) {
    match rgb {
        Some(true) => ("关闭 RGB", 1302, false),
        Some(false) => ("打开 RGB", 1301, false),
        None => ("RGB 状态未知", 0, true),
    }
}

pub fn run() -> io::Result<()> {
    let mut app = Box::new(TrayApp::new()?);
    app.start()?;
    let mut message = Msg::default();
    unsafe {
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    app.stop();
    Ok(())
}

pub fn smoke() -> io::Result<()> {
    let mut app = Box::new(TrayApp::new()?);
    app.smoke()
}

pub fn install_autostart() -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let command = format!("\"{}\" tray", exe.display());
    let value = wide(&command);
    let sub_key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = wide("chub-lite");
    unsafe {
        let mut key: Hkey = ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            sub_key.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut key,
        ) != 0
        {
            return Err(last_error());
        }
        let status = RegSetValueExW(
            key,
            name.as_ptr(),
            0,
            REG_SZ,
            value.as_ptr() as *const u8,
            (value.len() * 2) as u32,
        );
        RegCloseKey(key);
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status));
        }
    }
    Ok(())
}

pub fn remove_autostart() -> io::Result<()> {
    let sub_key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = wide("chub-lite");
    unsafe {
        let mut key: Hkey = ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            sub_key.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut key,
        ) != 0
        {
            return Err(last_error());
        }
        RegDeleteValueW(key, name.as_ptr());
        RegCloseKey(key);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::rgb_menu_action;

    #[test]
    fn rgb_action_depends_on_state() {
        assert_eq!(rgb_menu_action(Some(true)), ("关闭 RGB", 1302, false));
        assert_eq!(rgb_menu_action(Some(false)), ("打开 RGB", 1301, false));
        assert_eq!(rgb_menu_action(None), ("RGB 状态未知", 0, true));
    }
}

