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

use crate::autostart;
use crate::panel::{self, PanelGfx, PanelModel};

type Hwnd = *mut core::ffi::c_void;
type Hmenu = *mut core::ffi::c_void;
type Hicon = *mut core::ffi::c_void;
type Hfont = *mut core::ffi::c_void;
type Hcursor = *mut core::ffi::c_void;
type Hbrush = *mut core::ffi::c_void;
type Hinstance = *mut core::ffi::c_void;
type Hdevnotify = *mut core::ffi::c_void;

const WM_COMMAND: u32 = 0x0111;
const WM_CLOSE: u32 = 0x0010;
const WM_DESTROY: u32 = 0x0002;
const WM_DEVICECHANGE: u32 = 0x0219;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETFONT: u32 = 0x0030;
const WM_SETICON: u32 = 0x0080;
const WM_HSCROLL: u32 = 0x0114;
const WM_TIMER: u32 = 0x0113;
const WM_CTLCOLORBTN: u32 = 0x0135;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const WM_APP_TRAY: u32 = 0x8001;
const TIMER_VOLUME: usize = 1;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;

const ID_REFRESH: usize = 201;
const ID_QUIT: usize = 202;
const ID_VOLUME_SLIDER: usize = 301;
const ID_AUTOSTART_CHECK: usize = 302;
const ID_AUTOSTART_MENU: usize = 1600;
const BM_SETCHECK: u32 = 0x00F1;
const BST_CHECKED: usize = 1;
const BS_AUTOCHECKBOX: u32 = 0x0003;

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
const MF_GRAYED: u32 = 0x00000001;
const MF_DISABLED: u32 = 0x00000002;
const MF_CHECKED: u32 = 0x00000008;
const MF_SEPARATOR: u32 = 0x00000800;
const TPM_LEFTALIGN: u32 = 0x0000;
const TPM_RIGHTBUTTON: u32 = 0x0002;
const TBS_AUTOTICKS: u32 = 0x0001;
const TBM_SETRANGE: u32 = 0x0406;
const TBM_SETPOS: u32 = 0x0405;
const TBM_GETPOS: u32 = 0x0400;
const TBM_SETTICFREQ: u32 = 0x0414;

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF0000;
const WS_THICKFRAME: u32 = 0x00040000;
const WS_MAXIMIZEBOX: u32 = 0x00010000;
const WS_CLIPCHILDREN: u32 = 0x02000000;
const WS_TABSTOP: u32 = 0x00010000;
const WS_CHILD: u32 = 0x40000000;
const WS_VISIBLE: u32 = 0x10000000;
const IDI_APPLICATION: usize = 32512;
const IDC_ARROW: usize = 32512;
const GWLP_USERDATA: i32 = -21;
#[allow(dead_code)]
const PM_REMOVE: u32 = 0x0001;
const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;

const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;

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
    #[allow(dead_code)]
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
    fn GetSystemMetrics(index: i32) -> i32;
    fn SendMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn EnableWindow(hwnd: Hwnd, enable: i32) -> i32;
    fn InvalidateRect(hwnd: Hwnd, rect: *const core::ffi::c_void, erase: i32) -> i32;
    fn AdjustWindowRectEx(rect: *mut panel::Rect, style: u32, menu: i32, ex_style: u32) -> i32;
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
    volume_slider: Hwnd,
    autostart_check: Hwnd,
    last_rgb: Option<Instant>,
    speaker: Option<Device>,
    model: PanelModel,
    panel_gfx: PanelGfx,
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
                volume_slider: ptr::null_mut(),
                autostart_check: ptr::null_mut(),
                last_rgb: None,
                speaker: None,
                model: PanelModel::default(),
                panel_gfx: PanelGfx::new(dpi),
                notify: ptr::null_mut(),
                icon,
                font,
                scale: dpi as f32 / 96.0,
                instance,
            })
        }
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
            hbr_background: self.panel_gfx.background_brush() as Hbrush,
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
                    self.speaker = None;
                    if attempt < 2 {
                        std::thread::sleep(Duration::from_millis(800));
                    } else {
                        return Err(error);
                    }
                }
            }
        }
        unreachable!()
    }

    fn invalidate(&self) {
        if !self.panel.is_null() {
            unsafe {
                InvalidateRect(self.panel, ptr::null(), 0);
            }
        }
    }

    fn update_tip_from_model(&self) {
        match self.model.status.as_ref() {
            Some(status) => self.set_tip(&panel::summary_tip(status)),
            None => self.set_tip("chub-lite: 音箱未连接"),
        }
    }

    fn sync_controls(&mut self) {
        if !self.volume_slider.is_null() {
            unsafe {
                let connected = self.model.status.is_some();
                let has_volume = self
                    .model
                    .status
                    .as_ref()
                    .and_then(Status::volume)
                    .is_some();
                ShowWindow(
                    self.volume_slider,
                    if connected { SW_SHOW } else { SW_HIDE },
                );
                EnableWindow(self.volume_slider, (connected && has_volume) as i32);
                if let Some(volume) = self.model.shown_volume() {
                    SendMessageW(self.volume_slider, TBM_SETPOS, 1, volume.min(100) as isize);
                }
            }
        }
        if !self.autostart_check.is_null() {
            unsafe {
                EnableWindow(self.autostart_check, self.model.autostart.is_some() as i32);
                SendMessageW(
                    self.autostart_check,
                    BM_SETCHECK,
                    if self.model.autostart == Some(true) {
                        BST_CHECKED
                    } else {
                        0
                    },
                    0,
                );
            }
        }
    }

    fn apply_status(&mut self, status: Status) {
        self.model.status = Some(status);
        self.model.connection_error = None;
        self.model.display_volume = None;
        self.model.notice = None;
        self.sync_controls();
        self.invalidate();
        self.update_tip_from_model();
    }

    fn reload_device_state(&mut self) {
        self.model.notice = None;
        match self.read_device_status() {
            Ok(status) => {
                self.model.status = Some(status);
                self.model.connection_error = None;
            }
            Err(error) => {
                self.model.status = None;
                self.model.connection_error = Some(error.to_string());
            }
        }
        self.model.display_volume = None;
        match autostart::is_enabled() {
            Ok(enabled) => self.model.autostart = Some(enabled),
            Err(error) => {
                self.model.autostart = None;
                self.model.notice = Some(format!("读取开机自启失败：{error}"));
            }
        }
        self.sync_controls();
        self.invalidate();
        self.update_tip_from_model();
    }

    /// Commit the debounced volume preview, or roll the UI back on failure.
    fn flush_pending_volume(&mut self) -> Result<(), String> {
        let Some(volume) = self.model.display_volume else {
            return Ok(());
        };
        let result = (|| -> io::Result<Status> {
            let device = self.ensure_speaker()?;
            device.write_command(&set_command(CMD_VOLUME, volume_to_raw(volume.min(100))))
        })();
        match result {
            Ok(status) => {
                self.apply_status(status);
                Ok(())
            }
            Err(error) => {
                self.speaker = None;
                self.model.display_volume = None;
                self.model.notice = Some(format!("音量设置失败：{error}"));
                self.sync_controls();
                self.invalidate();
                self.set_tip("chub-lite: 音量设置失败");
                Err(error.to_string())
            }
        }
    }

    fn toggle_autostart(&mut self) {
        let current = match autostart::is_enabled() {
            Ok(value) => value,
            Err(error) => {
                self.model.autostart = None;
                self.model.notice = Some(format!("读取开机自启失败：{error}"));
                self.sync_controls();
                self.invalidate();
                self.set_tip("chub-lite: 读取开机自启失败");
                return;
            }
        };
        match autostart::set_enabled(!current) {
            Ok(()) => {
                self.model.notice = None;
                match autostart::is_enabled() {
                    Ok(value) => self.model.autostart = Some(value),
                    Err(error) => {
                        self.model.autostart = None;
                        self.model.notice = Some(format!("读取开机自启失败：{error}"));
                    }
                }
            }
            Err(error) => {
                self.model.autostart = autostart::is_enabled().ok();
                self.model.notice = Some(format!("设置开机自启失败：{error}"));
                self.set_tip("chub-lite: 开机自启设置失败");
            }
        }
        self.sync_controls();
        self.invalidate();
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
        if !self.panel.is_null() {
            unsafe {
                ShowWindow(self.panel, SW_SHOW);
                SetForegroundWindow(self.panel);
            }
            self.reload_device_state();
            return;
        }

        let layout = panel::layout(self.scale);
        let style = (WS_OVERLAPPEDWINDOW & !(WS_THICKFRAME | WS_MAXIMIZEBOX)) | WS_CLIPCHILDREN;
        let mut frame = panel::Rect {
            left: 0,
            top: 0,
            right: layout.width,
            bottom: layout.height,
        };
        unsafe {
            AdjustWindowRectEx(&mut frame, style, 0, 0);
        }
        let outer_width = frame.width();
        let outer_height = frame.height();
        let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let screen_height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let left = ((screen_width - outer_width) / 2).max(0);
        let top = ((screen_height - outer_height) / 2).max(0);
        let class = wide("ChubLitePanel");
        let title = wide("chub-lite 状态");
        self.panel = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                style,
                left,
                top,
                outer_width,
                outer_height,
                ptr::null_mut(),
                ptr::null_mut(),
                self.instance,
                ptr::null_mut(),
            )
        };
        if self.panel.is_null() {
            return;
        }
        unsafe {
            SetWindowLongPtrW(self.panel, GWLP_USERDATA, self as *mut TrayApp as isize);
            SendMessageW(self.panel, WM_SETICON, 0, self.icon as isize);
            SendMessageW(self.panel, WM_SETICON, 1, self.icon as isize);
        }
        let button_class = wide("Button");
        let autostart_text = wide("开机时自动启动");
        self.autostart_check = unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                autostart_text.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
                layout.autostart.left,
                layout.autostart.top,
                layout.autostart.width(),
                layout.autostart.height(),
                self.panel,
                ID_AUTOSTART_CHECK as Hmenu,
                self.instance,
                ptr::null_mut(),
            )
        };

        let track_class = wide("msctls_trackbar32");
        self.volume_slider = unsafe {
            CreateWindowExW(
                0,
                track_class.as_ptr(),
                ptr::null(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | TBS_AUTOTICKS,
                layout.slider.left,
                layout.slider.top,
                layout.slider.width(),
                layout.slider.height(),
                self.panel,
                ID_VOLUME_SLIDER as Hmenu,
                self.instance,
                ptr::null_mut(),
            )
        };
        unsafe {
            SendMessageW(self.volume_slider, TBM_SETRANGE, 1, (100isize) << 16);
            SendMessageW(self.volume_slider, TBM_SETTICFREQ, 10, 0);
        }

        let refresh = wide("刷新");
        let refresh_button = unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                refresh.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                layout.refresh.left,
                layout.refresh.top,
                layout.refresh.width(),
                layout.refresh.height(),
                self.panel,
                ID_REFRESH as Hmenu,
                self.instance,
                ptr::null_mut(),
            )
        };
        let quit = wide("退出");
        let quit_button = unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                quit.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                layout.quit.left,
                layout.quit.top,
                layout.quit.width(),
                layout.quit.height(),
                self.panel,
                ID_QUIT as Hmenu,
                self.instance,
                ptr::null_mut(),
            )
        };
        for control in [
            self.autostart_check,
            self.volume_slider,
            refresh_button,
            quit_button,
        ] {
            if !control.is_null() {
                unsafe {
                    SendMessageW(control, WM_SETFONT, self.font as usize, 1);
                }
            }
        }
        unsafe {
            ShowWindow(self.panel, SW_SHOW);
            SetForegroundWindow(self.panel);
        }
        self.reload_device_state();
    }

    fn refresh_panel(&mut self) {
        if self.panel.is_null() {
            return;
        }
        if self.flush_pending_volume().is_err() {
            return;
        }
        self.reload_device_state();
    }

    fn append(menu: Hmenu, flags: u32, id: usize, text: &str) {
        let wide_text = wide(text);
        unsafe {
            AppendMenuW(menu, flags, id, wide_text.as_ptr());
        }
    }

    fn popup_menu(&mut self) {
        let _ = self.flush_pending_volume();
        let status = self
            .ensure_speaker()
            .ok()
            .and_then(|device| device.status().ok());
        if status.is_none() {
            self.speaker = None;
        }
        let state = TrayMenuState::from_status(status.as_ref());
        let autostart_state = autostart::is_enabled();
        unsafe {
            let menu = CreatePopupMenu();
            Self::append(menu, MF_STRING, 1001, "状态面板");
            Self::append(menu, MF_SEPARATOR, 0, "");

            let eq_ready = state.eq.is_some();
            let eq = CreatePopupMenu();
            for index in 0..5u8 {
                let mut flags = MF_STRING;
                if state.eq == Some(index) {
                    flags |= MF_CHECKED;
                }
                if !eq_ready {
                    flags |= MF_GRAYED;
                }
                Self::append(eq, flags, 1100 + index as usize, eq_name(index));
            }
            Self::append(
                menu,
                MF_POPUP | if eq_ready { 0 } else { MF_GRAYED },
                eq as usize,
                "音效",
            );

            let light_ready = state.light.is_some();
            let light = CreatePopupMenu();
            for index in 1..=6u8 {
                let mut flags = MF_STRING;
                if state.light == Some(index) {
                    flags |= MF_CHECKED;
                }
                if !light_ready {
                    flags |= MF_GRAYED;
                }
                Self::append(
                    light,
                    flags,
                    1200 + index as usize,
                    light_effect_name(index),
                );
            }
            Self::append(
                menu,
                MF_POPUP | if light_ready { 0 } else { MF_GRAYED },
                light as usize,
                "灯效",
            );

            let (rgb_label, rgb_id, rgb_disabled, rgb_checked) = state.rgb_item();
            Self::append(
                menu,
                MF_STRING
                    | if rgb_disabled { MF_GRAYED } else { 0 }
                    | if rgb_checked { MF_CHECKED } else { 0 },
                rgb_id,
                rgb_label,
            );
            let volume_label = state.volume_label();
            Self::append(
                menu,
                MF_STRING | MF_GRAYED | MF_DISABLED,
                0,
                &volume_label,
            );
            let volume_flags = if state.volume.is_some() {
                MF_STRING
            } else {
                MF_STRING | MF_GRAYED | MF_DISABLED
            };
            Self::append(menu, volume_flags, 1401, "音量 +5");
            Self::append(menu, volume_flags, 1402, "音量 -5");

            let channel_ready = state.channel.is_some();
            let channel = CreatePopupMenu();
            for (index, name) in ["USB", "蓝牙", "AUX", "混合"].iter().enumerate() {
                let mut flags = MF_STRING;
                if state.channel == Some(index) {
                    flags |= MF_CHECKED;
                }
                if !channel_ready {
                    flags |= MF_GRAYED;
                }
                Self::append(channel, flags, 1500 + index, name);
            }
            Self::append(
                menu,
                MF_POPUP | if channel_ready { 0 } else { MF_GRAYED },
                channel as usize,
                "输入通道",
            );

            Self::append(menu, MF_SEPARATOR, 0, "");
            match autostart_state {
                Ok(true) => Self::append(
                    menu,
                    MF_STRING | MF_CHECKED,
                    ID_AUTOSTART_MENU,
                    "开机自启",
                ),
                Ok(false) => {
                    Self::append(menu, MF_STRING, ID_AUTOSTART_MENU, "开机自启")
                }
                Err(_) => Self::append(
                    menu,
                    MF_STRING | MF_GRAYED,
                    ID_AUTOSTART_MENU,
                    "开机自启（状态未知）",
                ),
            }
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
        if self.flush_pending_volume().is_err() {
            return;
        }
        let result = (|| -> io::Result<Option<Status>> {
            let device = self.ensure_speaker()?;
            match command {
                1100..=1104 => {
                    let target = (command - 1100) as u8;
                    let status = device.status()?;
                    if status.eq_index() == Some(target) {
                        Ok(Some(status))
                    } else {
                        Ok(Some(device.write_command(&set_command(CMD_EQ_INDEX, target))?))
                    }
                }
                1201..=1206 => {
                    let target = (command - 1200) as u8;
                    let status = device.status()?;
                    if status.light_effect() == Some(target) {
                        Ok(Some(status))
                    } else {
                        Ok(Some(device.write_command(&set_command(
                            CMD_LIGHT_EFFECT,
                            target,
                        ))?))
                    }
                }
                1301 | 1302 => {
                    let target = command == 1301;
                    let before = device.status()?;
                    if before.rgb() == Some(target) {
                        Ok(Some(before))
                    } else {
                        Ok(Some(device.write_command(&set_command(
                            CMD_RGB,
                            if target { 1 } else { 0 },
                        ))?))
                    }
                }
                1401 | 1402 => {
                    let status = device.status()?;
                    let current = status.volume().ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidData, "无法读取当前音量")
                    })?;
                    let delta = if command == 1401 { 5 } else { -5 };
                    let target = (current as i16 + delta).clamp(0, 100) as u8;
                    if target == current {
                        Ok(Some(status))
                    } else {
                        Ok(Some(device.write_command(&set_command(
                            CMD_VOLUME,
                            volume_to_raw(target),
                        ))?))
                    }
                }
                1500..=1503 => {
                    let index = command - 1500;
                    let status = device.status()?;
                    if status.channel() == Some(index) {
                        Ok(Some(status))
                    } else {
                        let next = if index == 3 {
                            set_command(CMD_MIX_CHANNEL, 1)
                        } else {
                            set_command(CMD_CHANNEL, index as u8)
                        };
                        Ok(Some(device.write_command(&next)?))
                    }
                }
                _ => Ok(None),
            }
        })();
        match result {
            Ok(Some(status)) => {
                if command == 1301 || command == 1302 {
                    std::thread::sleep(Duration::from_millis(1200));
                }
                self.apply_status(status);
            }
            Ok(None) => {}
            Err(error) => {
                self.speaker = None;
                self.model.notice = Some(format!("操作失败：{error}"));
                self.invalidate();
                self.set_tip("chub-lite: 操作失败");
            }
        }
    }

    fn on_device_change(&mut self, event: u32) {
        if !self.panel.is_null() {
            unsafe {
                KillTimer(self.panel, TIMER_VOLUME);
            }
        }
        if event == DBT_DEVICEARRIVAL {
            self.speaker = None;
            self.model.display_volume = None;
            self.reload_device_state();
        } else if event == DBT_DEVICEREMOVECOMPLETE {
            self.speaker = None;
            self.model.status = None;
            self.model.display_volume = None;
            self.model.connection_error = Some("设备已断开".to_string());
            self.model.notice = None;
            self.sync_controls();
            self.invalidate();
            self.set_tip("chub-lite: 音箱已断开");
        }
    }

    #[allow(dead_code)]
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
                ID_REFRESH => app.refresh_panel(),
                ID_QUIT | 1099 => {
                    let _ = app.flush_pending_volume();
                    PostQuitMessage(0);
                }
                ID_AUTOSTART_MENU | ID_AUTOSTART_CHECK => app.toggle_autostart(),
                other => app.run_command(other),
            }
            0
        }
        WM_HSCROLL => {
            if !app.volume_slider.is_null() {
                let volume =
                    SendMessageW(app.volume_slider, TBM_GETPOS, 0, 0).max(0).min(100) as u8;
                app.model.display_volume = Some(volume);
                app.invalidate();
                SetTimer(app.panel, TIMER_VOLUME, 350, ptr::null());
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_VOLUME && !app.volume_slider.is_null() {
                KillTimer(app.panel, TIMER_VOLUME);
                let volume =
                    SendMessageW(app.volume_slider, TBM_GETPOS, 0, 0).max(0).min(100) as u8;
                app.model.display_volume = Some(volume);
                let _ = app.flush_pending_volume();
            }
            0
        }
        WM_PAINT => {
            if hwnd == app.panel && !app.panel.is_null() {
                app.panel_gfx.paint(app.panel, &app.model);
                return 0;
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_ERASEBKGND => {
            if hwnd == app.panel {
                1
            } else {
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            if hwnd == app.panel {
                PanelGfx::set_transparent(wparam);
                if wparam == app.volume_slider as usize {
                    app.panel_gfx.card_brush() as isize
                } else {
                    app.panel_gfx.background_brush() as isize
                }
            } else {
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }
        WM_DEVICECHANGE => {
            app.on_device_change(wparam as u32);
            0
        }
        WM_CLOSE => {
            if hwnd == app.panel {
                let _ = app.flush_pending_volume();
                KillTimer(app.panel, TIMER_VOLUME);
                DestroyWindow(app.panel);
                app.panel = ptr::null_mut();
                app.volume_slider = ptr::null_mut();
                app.autostart_check = ptr::null_mut();
            }
            0
        }
        WM_DESTROY => {
            if hwnd == app.hwnd {
                PostQuitMessage(0);
            } else if hwnd == app.panel {
                app.panel = ptr::null_mut();
                app.volume_slider = ptr::null_mut();
                app.autostart_check = ptr::null_mut();
            }
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TrayMenuState {
    connected: bool,
    eq: Option<u8>,
    light: Option<u8>,
    channel: Option<usize>,
    rgb: Option<bool>,
    volume: Option<u8>,
}

impl TrayMenuState {
    fn from_status(status: Option<&Status>) -> Self {
        match status {
            Some(status) => TrayMenuState {
                connected: true,
                eq: status.eq_index(),
                light: status.light_effect(),
                channel: status.channel(),
                rgb: status.rgb(),
                volume: status.volume(),
            },
            None => TrayMenuState {
                connected: false,
                eq: None,
                light: None,
                channel: None,
                rgb: None,
                volume: None,
            },
        }
    }

    /// (label, command id, disabled, checked) for the stateful RGB item.
    fn rgb_item(&self) -> (&'static str, usize, bool, bool) {
        match self.rgb {
            Some(true) => ("RGB 灯光", 1302, false, true),
            Some(false) => ("RGB 灯光", 1301, false, false),
            None => ("RGB 状态未知", 0, true, false),
        }
    }

    fn volume_label(&self) -> String {
        match self.volume {
            Some(volume) => format!("当前音量：{volume}%"),
            None => "当前音量：未知".to_string(),
        }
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

#[allow(dead_code)]
pub fn smoke() -> io::Result<()> {
    let mut app = Box::new(TrayApp::new()?);
    app.smoke()
}

#[cfg(test)]
mod tests {
    use super::TrayMenuState;
    use chub_protocol::Status;

    fn status(params: &[(u8, &[u8])]) -> Status {
        let mut tlv = Vec::new();
        for (id, value) in params {
            tlv.push(*id);
            tlv.push(value.len() as u8);
            tlv.extend_from_slice(value);
        }
        let mut frame = vec![0x00, 0xA5, 0x5A, 0xFC, tlv.len() as u8, 0x90, 0x03];
        frame.extend_from_slice(&tlv);
        frame.push(0);
        Status::parse(&frame).expect("fixture must parse")
    }

    #[test]
    fn menu_state_reflects_checked_selections() {
        let status = status(&[
            (48, &[3]),
            (52, &[1]),
            (64, &[2]),
            (116, &[5]),
            (133, &[1, 1, 2, 1]),
        ]);
        let state = TrayMenuState::from_status(Some(&status));
        assert!(state.connected);
        assert_eq!(state.eq, Some(2));
        assert_eq!(state.light, Some(3));
        assert_eq!(state.channel, Some(2));
        assert_eq!(state.rgb, Some(true));
        assert_eq!(state.volume, Some(30));
        assert_eq!(state.volume_label(), "当前音量：30%");
        assert_eq!(state.rgb_item(), ("RGB 灯光", 1302, false, true));
    }

    #[test]
    fn rgb_item_is_unchecked_when_off() {
        let status = status(&[(52, &[0])]);
        let state = TrayMenuState::from_status(Some(&status));
        assert_eq!(state.rgb, Some(false));
        assert_eq!(state.rgb_item(), ("RGB 灯光", 1301, false, false));
        assert_eq!(state.volume_label(), "当前音量：未知");
    }

    #[test]
    fn missing_or_disconnected_state_has_no_selection() {
        let disconnected = TrayMenuState::from_status(None);
        assert!(!disconnected.connected);
        assert_eq!(disconnected.eq, None);
        assert_eq!(disconnected.light, None);
        assert_eq!(disconnected.channel, None);
        assert_eq!(disconnected.rgb, None);
        assert_eq!(disconnected.volume, None);
        assert_eq!(disconnected.rgb_item(), ("RGB 状态未知", 0, true, false));
        assert_eq!(disconnected.volume_label(), "当前音量：未知");

        let empty = status(&[]);
        let partial = TrayMenuState::from_status(Some(&empty));
        assert!(partial.connected);
        assert_eq!(partial.eq, None);
        assert_eq!(partial.light, None);
        assert_eq!(partial.channel, None);
        assert_eq!(partial.rgb, None);
        assert_eq!(partial.volume, None);
    }
}
