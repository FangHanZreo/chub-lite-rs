//! Fixed-size, DPI-scaled status panel rendered with GDI.
//!
//! This module owns the view model, pure layout calculations, text formatting
//! and painting. Device access and registry access stay in `tray.rs`.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr;

use chub_protocol::{eq_name, light_effect_name, Status};

type Hwnd = *mut core::ffi::c_void;
type Hdc = *mut core::ffi::c_void;
type Hbrush = *mut core::ffi::c_void;
type Hpen = *mut core::ffi::c_void;
type Hfont = *mut core::ffi::c_void;
type Hbitmap = *mut core::ffi::c_void;
type Hobject = *mut core::ffi::c_void;

const MISSING: &str = "—";
const DT_CENTER: u32 = 0x0000_0001;
const DT_RIGHT: u32 = 0x0000_0002;
const DT_VCENTER: u32 = 0x0000_0004;
const DT_SINGLELINE: u32 = 0x0000_0020;
const DT_NOPREFIX: u32 = 0x0000_0800;
const DT_END_ELLIPSIS: u32 = 0x0000_8000;
const TRANSPARENT: i32 = 1;
const SRCCOPY: u32 = 0x00CC_0020;
const NULL_PEN_INDEX: i32 = 8;
const DEFAULT_GUI_FONT_INDEX: i32 = 17;

const fn rgb(red: u8, green: u8, blue: u8) -> u32 {
    (red as u32) | ((green as u32) << 8) | ((blue as u32) << 16)
}

const COLOR_BACKGROUND: u32 = rgb(245, 247, 250);
const COLOR_CARD: u32 = rgb(255, 255, 255);
const COLOR_BORDER: u32 = rgb(226, 232, 240);
const COLOR_TITLE: u32 = rgb(15, 23, 42);
const COLOR_LABEL: u32 = rgb(100, 116, 139);
const COLOR_VALUE: u32 = rgb(30, 41, 59);
const COLOR_ACCENT: u32 = rgb(37, 99, 235);
const COLOR_SUCCESS: u32 = rgb(22, 163, 74);
const COLOR_SUCCESS_BG: u32 = rgb(220, 252, 231);
const COLOR_DANGER: u32 = rgb(220, 38, 38);
const COLOR_DANGER_BG: u32 = rgb(254, 226, 226);

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[repr(C)]
struct PaintStruct {
    hdc: Hdc,
    erase: i32,
    paint: Rect,
    restore: i32,
    inc_update: i32,
    reserved: [u8; 32],
}

impl Default for PaintStruct {
    fn default() -> Self {
        PaintStruct {
            hdc: ptr::null_mut(),
            erase: 0,
            paint: Rect::default(),
            restore: 0,
            inc_update: 0,
            reserved: [0; 32],
        }
    }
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
    fn GetStockObject(object: i32) -> Hobject;
    fn DeleteObject(object: Hobject) -> i32;
    fn CreateSolidBrush(color: u32) -> Hbrush;
    fn CreatePen(style: i32, width: i32, color: u32) -> Hpen;
    fn SelectObject(dc: Hdc, object: Hobject) -> Hobject;
    fn CreateCompatibleDC(dc: Hdc) -> Hdc;
    fn CreateCompatibleBitmap(dc: Hdc, width: i32, height: i32) -> Hbitmap;
    fn DeleteDC(dc: Hdc) -> i32;
    fn BitBlt(
        destination: Hdc,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        source: Hdc,
        source_x: i32,
        source_y: i32,
        rop: u32,
    ) -> i32;
    fn RoundRect(dc: Hdc, left: i32, top: i32, right: i32, bottom: i32, width: i32, height: i32) -> i32;
    fn SetBkMode(dc: Hdc, mode: i32) -> i32;
    fn SetTextColor(dc: Hdc, color: u32) -> u32;
    fn DrawTextW(dc: Hdc, text: *const u16, length: i32, rect: *mut Rect, format: u32) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn BeginPaint(hwnd: Hwnd, paint: *mut PaintStruct) -> Hdc;
    fn EndPaint(hwnd: Hwnd, paint: *const PaintStruct) -> i32;
    fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn FillRect(dc: Hdc, rect: *const Rect, brush: Hbrush) -> i32;
}

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(std::iter::once(0)).collect()
}

fn px(value: f32, scale: f32) -> i32 {
    (value * scale).round() as i32
}

fn logical(scale: f32, x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        left: px(x as f32, scale),
        top: px(y as f32, scale),
        right: px((x + width) as f32, scale),
        bottom: px((y + height) as f32, scale),
    }
}

/// Positions of the window and all native child controls at the given scale.
#[derive(Debug, Clone)]
pub struct Layout {
    pub scale: f32,
    pub width: i32,
    pub height: i32,
    pub title: Rect,
    pub subtitle: Rect,
    pub badge: Rect,
    pub card_sound: Rect,
    pub card_device: Rect,
    pub sound_title: Rect,
    pub device_title: Rect,
    pub notice: Rect,
    pub autostart: Rect,
    pub refresh: Rect,
    pub quit: Rect,
    pub slider: Rect,
}

impl Layout {
    /// Rectangle in logical 96-DPI coordinates, scaled to physical pixels.
    pub fn rect(&self, x: i32, y: i32, width: i32, height: i32) -> Rect {
        logical(self.scale, x, y, width, height)
    }
}

pub fn layout(scale: f32) -> Layout {
    Layout {
        scale,
        width: px(500.0, scale),
        height: px(450.0, scale),
        title: logical(scale, 24, 14, 310, 26),
        subtitle: logical(scale, 24, 40, 310, 16),
        badge: logical(scale, 384, 22, 92, 24),
        card_sound: logical(scale, 20, 64, 460, 178),
        card_device: logical(scale, 20, 252, 460, 128),
        sound_title: logical(scale, 36, 76, 300, 20),
        device_title: logical(scale, 36, 264, 300, 20),
        notice: logical(scale, 36, 382, 428, 16),
        autostart: logical(scale, 24, 404, 220, 26),
        refresh: logical(scale, 316, 404, 76, 30),
        quit: logical(scale, 404, 404, 76, 30),
        slider: logical(scale, 96, 184, 310, 32),
    }
}

/// View state shown by the panel. `None` means the information is unknown.
#[derive(Default)]
pub struct PanelModel {
    pub status: Option<Status>,
    pub connection_error: Option<String>,
    pub display_volume: Option<u8>,
    pub autostart: Option<bool>,
    pub notice: Option<String>,
}

impl PanelModel {
    pub fn shown_volume(&self) -> Option<u8> {
        self.display_volume
            .or_else(|| self.status.as_ref().and_then(Status::volume))
    }
}

fn missing_or(value: Option<String>) -> String {
    value.unwrap_or_else(|| MISSING.to_string())
}

pub fn eq_text(status: &Status) -> String {
    status
        .eq_index()
        .map(|index| eq_name(index).to_string())
        .unwrap_or_else(|| MISSING.to_string())
}

pub fn light_text(status: &Status) -> String {
    status
        .light_effect()
        .map(|index| light_effect_name(index).to_string())
        .unwrap_or_else(|| MISSING.to_string())
}

pub fn brightness_text(status: &Status) -> String {
    missing_or(status.light().map(|value| format!("{value}%")))
}

pub fn rgb_text(status: &Status) -> String {
    missing_or(status.rgb().map(|on| if on { "开启" } else { "关闭" }.to_string()))
}

pub fn channel_text(status: &Status) -> String {
    missing_or(
        status
            .channel()
            .map(|_| status.channel_display().to_string()),
    )
}

pub fn firmware_text(status: &Status) -> String {
    let (bt, tx, rx) = status.firmware();
    if bt.is_none() && tx.is_none() && rx.is_none() {
        return MISSING.to_string();
    }
    let opt = |value: Option<u8>| value.map(|v| v.to_string()).unwrap_or_else(|| MISSING.to_string());
    format!("{} / TX {} / RX {}", opt(bt), opt(tx), opt(rx))
}

pub fn subwoofer_text(status: &Status) -> String {
    missing_or(status.byte(121).map(|value| {
        if value != 0 { "已连接" } else { "未连接" }.to_string()
    }))
}

fn timer_text(value: Option<(u8, u8)>) -> String {
    match value {
        None => MISSING.to_string(),
        Some((0, _)) => "关闭".to_string(),
        Some((_, duration)) => format!("开启 · 时长 {duration}"),
    }
}

pub fn sleep_text(status: &Status) -> String {
    timer_text(status.sleep())
}

pub fn standby_text(status: &Status) -> String {
    timer_text(status.standby())
}

pub fn bands_text(status: &Status) -> String {
    missing_or(status.bands().map(|bands| {
        bands
            .iter()
            .map(|value| {
                if *value > 0 {
                    format!("+{value}")
                } else {
                    value.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }))
}

pub fn volume_text(model: &PanelModel) -> String {
    missing_or(model.shown_volume().map(|value| format!("{value}%")))
}

/// One-line tray tooltip derived from the same status as the panel and menu.
pub fn summary_tip(status: &Status) -> String {
    let volume = missing_or(status.volume().map(|value| format!("{value}%")));
    format!(
        "chub-lite: {} · 音量 {} · {}",
        eq_text(status),
        volume,
        channel_text(status)
    )
}

fn create_font(dpi: u32, points: f32, weight: i32) -> Hfont {
    let face = wide("Microsoft YaHei UI");
    let height = -((points * dpi as f32 + 36.0) / 72.0).round() as i32;
    let font = unsafe {
        CreateFontW(
            height, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr(),
        )
    };
    if font.is_null() {
        unsafe { GetStockObject(DEFAULT_GUI_FONT_INDEX) as Hfont }
    } else {
        font
    }
}

/// Cached fonts and brushes for panel painting.
pub struct PanelGfx {
    scale: f32,
    background: Hbrush,
    card: Hbrush,
    border: Hpen,
    divider: Hbrush,
    success_bg: Hbrush,
    danger_bg: Hbrush,
    title_font: Hfont,
    section_font: Hfont,
    body_font: Hfont,
    small_font: Hfont,
}

impl PanelGfx {
    pub fn new(dpi: u32) -> Self {
        let scale = dpi.max(96) as f32 / 96.0;
        let (background, card, border, divider, success_bg, danger_bg) = unsafe {
            (
                CreateSolidBrush(COLOR_BACKGROUND),
                CreateSolidBrush(COLOR_CARD),
                CreatePen(0, 1, COLOR_BORDER),
                CreateSolidBrush(COLOR_BORDER),
                CreateSolidBrush(COLOR_SUCCESS_BG),
                CreateSolidBrush(COLOR_DANGER_BG),
            )
        };
        PanelGfx {
            scale,
            background,
            card,
            border,
            divider,
            success_bg,
            danger_bg,
            title_font: create_font(dpi, 15.0, 600),
            section_font: create_font(dpi, 10.5, 600),
            body_font: create_font(dpi, 10.0, 400),
            small_font: create_font(dpi, 9.0, 400),
        }
    }

    pub fn background_brush(&self) -> usize {
        self.background as usize
    }

    pub fn card_brush(&self) -> usize {
        self.card as usize
    }

    pub unsafe fn set_transparent(hdc: usize) {
        SetBkMode(hdc as Hdc, TRANSPARENT);
    }

    unsafe fn draw_text(
        &self,
        dc: Hdc,
        text: &str,
        rect: Rect,
        font: Hfont,
        color: u32,
        flags: u32,
    ) {
        let mut area = rect;
        let wide_text = wide(text);
        SelectObject(dc, font as Hobject);
        SetTextColor(dc, color);
        DrawTextW(
            dc,
            wide_text.as_ptr(),
            wide_text.len().saturating_sub(1) as i32,
            &mut area,
            flags | DT_NOPREFIX,
        );
    }

    unsafe fn rounded(&self, dc: Hdc, rect: Rect, radius: i32, brush: Hbrush, pen: Hpen) {
        let old_brush = SelectObject(dc, brush as Hobject);
        let old_pen = SelectObject(dc, pen as Hobject);
        RoundRect(
            dc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            radius,
            radius,
        );
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
    }

    unsafe fn card(&self, dc: Hdc, rect: Rect) {
        let radius = px(12.0, self.scale);
        self.rounded(dc, rect, radius, self.card, self.border);
    }

    unsafe fn pair(
        &self,
        dc: Hdc,
        layout: &Layout,
        y: i32,
        right: bool,
        label: &str,
        value: &str,
    ) {
        let (label_x, value_x, value_width) = if right {
            (282, 350, 114)
        } else {
            (36, 108, 166)
        };
        self.draw_text(
            dc,
            label,
            layout.rect(label_x, y, 64, 20),
            self.body_font,
            COLOR_LABEL,
            DT_VCENTER | DT_SINGLELINE,
        );
        self.draw_text(
            dc,
            value,
            layout.rect(value_x, y, value_width, 20),
            self.body_font,
            COLOR_VALUE,
            DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }

    /// Paint the whole panel into an off-screen bitmap and present it at once.
    pub unsafe fn paint(&self, hwnd: Hwnd, model: &PanelModel) {
        let mut paint = PaintStruct::default();
        let target = BeginPaint(hwnd, &mut paint);
        if target.is_null() {
            return;
        }
        let mut client = Rect::default();
        GetClientRect(hwnd, &mut client);
        let width = client.width().max(1);
        let height = client.height().max(1);
        let memory = CreateCompatibleDC(target);
        let bitmap = CreateCompatibleBitmap(target, width, height);
        let old_bitmap = SelectObject(memory, bitmap as Hobject);
        let full = Rect {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        FillRect(memory, &full, self.background);
        SetBkMode(memory, TRANSPARENT);

        let layout = layout(self.scale);
        self.draw_text(
            memory,
            "REDMI 电脑音箱 2 Pro",
            layout.title,
            self.title_font,
            COLOR_TITLE,
            DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        self.draw_text(
            memory,
            "chub-lite · 设备状态",
            layout.subtitle,
            self.small_font,
            COLOR_LABEL,
            DT_VCENTER | DT_SINGLELINE,
        );

        let connected = model.status.is_some();
        let badge_radius = layout.badge.height() / 2;
        self.rounded(
            memory,
            layout.badge,
            badge_radius,
            if connected { self.success_bg } else { self.danger_bg },
            GetStockObject(NULL_PEN_INDEX) as Hpen,
        );
        self.draw_text(
            memory,
            if connected { "● 已连接" } else { "● 未连接" },
            layout.badge,
            self.small_font,
            if connected { COLOR_SUCCESS } else { COLOR_DANGER },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        if let Some(status) = model.status.as_ref() {
            self.card(memory, layout.card_sound);
            self.draw_text(
                memory,
                "声音与灯光",
                layout.sound_title,
                self.section_font,
                COLOR_TITLE,
                DT_VCENTER | DT_SINGLELINE,
            );
            self.pair(memory, &layout, 105, false, "音效", &eq_text(status));
            self.pair(memory, &layout, 105, true, "灯效", &light_text(status));
            self.pair(memory, &layout, 131, false, "输入通道", &channel_text(status));
            self.pair(memory, &layout, 131, true, "亮度", &brightness_text(status));
            self.pair(memory, &layout, 157, false, "RGB", &rgb_text(status));

            let divider = layout.rect(36, 182, 428, 1);
            FillRect(memory, &divider, self.divider);
            self.draw_text(
                memory,
                "音量",
                layout.rect(36, 190, 60, 24),
                self.body_font,
                COLOR_LABEL,
                DT_VCENTER | DT_SINGLELINE,
            );
            self.draw_text(
                memory,
                &volume_text(model),
                layout.rect(412, 190, 52, 24),
                self.body_font,
                COLOR_ACCENT,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
            );

            self.card(memory, layout.card_device);
            self.draw_text(
                memory,
                "设备与固件",
                layout.device_title,
                self.section_font,
                COLOR_TITLE,
                DT_VCENTER | DT_SINGLELINE,
            );
            self.pair(memory, &layout, 292, false, "固件", &firmware_text(status));
            self.pair(memory, &layout, 292, true, "低音炮", &subwoofer_text(status));
            self.pair(memory, &layout, 316, false, "休眠", &sleep_text(status));
            self.pair(memory, &layout, 316, true, "待机", &standby_text(status));
            self.pair(memory, &layout, 340, false, "EQ 十段", &bands_text(status));
        } else {
            let empty = Rect {
                left: layout.card_sound.left,
                top: layout.card_sound.top,
                right: layout.card_device.right,
                bottom: layout.card_device.bottom,
            };
            self.card(memory, empty);
            self.draw_text(
                memory,
                "未连接音箱",
                layout.rect(40, 186, 420, 30),
                self.title_font,
                COLOR_TITLE,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            self.draw_text(
                memory,
                "请确认音箱已通过 USB 连接并切换到 USB 通道",
                layout.rect(40, 222, 420, 22),
                self.body_font,
                COLOR_LABEL,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            if let Some(error) = model.connection_error.as_ref() {
                self.draw_text(
                    memory,
                    error,
                    layout.rect(40, 250, 420, 20),
                    self.small_font,
                    COLOR_DANGER,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
            }
        }

        if let Some(notice) = model.notice.as_ref() {
            self.draw_text(
                memory,
                notice,
                layout.notice,
                self.small_font,
                COLOR_DANGER,
                DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }

        BitBlt(target, 0, 0, width, height, memory, 0, 0, SRCCOPY);
        SelectObject(memory, old_bitmap);
        DeleteObject(bitmap as Hobject);
        DeleteDC(memory);
        EndPaint(hwnd, &paint);
    }
}

impl Drop for PanelGfx {
    fn drop(&mut self) {
        unsafe {
            for object in [
                self.background as Hobject,
                self.card as Hobject,
                self.border as Hobject,
                self.divider as Hobject,
                self.success_bg as Hobject,
                self.danger_bg as Hobject,
                self.title_font as Hobject,
                self.section_font as Hobject,
                self.body_font as Hobject,
                self.small_font as Hobject,
            ] {
                if !object.is_null() {
                    DeleteObject(object);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn full_status() -> Status {
        status(&[
            (48, &[3]),
            (49, &[10]),
            (52, &[1]),
            (64, &[2]),
            (116, &[5]),
            (121, &[1]),
            (128, &[1]),
            (129, &[2]),
            (131, &[0]),
            (132, &[3]),
            (133, &[2, 1, 1, 1]),
            (113, &[49]),
            (119, &[32]),
            (120, &[35]),
            (140, &[6, 7, 8, 9, 10, 11, 12, 0, 5, 6]),
        ])
    }

    #[test]
    fn formats_connected_values() {
        let status = full_status();
        assert_eq!(eq_text(&status), "纯净人声");
        assert_eq!(light_text(&status), "星空闪烁");
        assert_eq!(brightness_text(&status), "100%");
        assert_eq!(rgb_text(&status), "开启");
        assert_eq!(channel_text(&status), "USB");
        assert_eq!(firmware_text(&status), "49 / TX 32 / RX 35");
        assert_eq!(subwoofer_text(&status), "已连接");
        assert_eq!(sleep_text(&status), "开启 · 时长 2");
        assert_eq!(standby_text(&status), "关闭");
        assert_eq!(bands_text(&status), "0 +1 +2 +3 +4 +5 +6 -6 -1 0");
        let model = PanelModel {
            status: Some(status),
            ..Default::default()
        };
        assert_eq!(volume_text(&model), "30%");
        assert_eq!(
            summary_tip(model.status.as_ref().unwrap()),
            "chub-lite: 纯净人声 · 音量 30% · USB"
        );
    }

    #[test]
    fn preview_overrides_confirmed_volume() {
        let model = PanelModel {
            status: Some(full_status()),
            display_volume: Some(77),
            ..Default::default()
        };
        assert_eq!(model.shown_volume(), Some(77));
        assert_eq!(volume_text(&model), "77%");
    }

    #[test]
    fn missing_fields_render_as_placeholder() {
        let empty = status(&[]);
        assert_eq!(eq_text(&empty), MISSING);
        assert_eq!(light_text(&empty), MISSING);
        assert_eq!(brightness_text(&empty), MISSING);
        assert_eq!(rgb_text(&empty), MISSING);
        assert_eq!(channel_text(&empty), MISSING);
        assert_eq!(firmware_text(&empty), MISSING);
        assert_eq!(subwoofer_text(&empty), MISSING);
        assert_eq!(sleep_text(&empty), MISSING);
        assert_eq!(standby_text(&empty), MISSING);
        assert_eq!(bands_text(&empty), MISSING);
        let model = PanelModel::default();
        assert_eq!(volume_text(&model), MISSING);
    }

    #[test]
    fn layout_stays_inside_client_and_does_not_overlap() {
        for scale in [1.0f32, 1.5, 2.0] {
            let l = layout(scale);
            let rects = [
                ("title", l.title),
                ("subtitle", l.subtitle),
                ("badge", l.badge),
                ("card_sound", l.card_sound),
                ("card_device", l.card_device),
                ("sound_title", l.sound_title),
                ("device_title", l.device_title),
                ("notice", l.notice),
                ("autostart", l.autostart),
                ("refresh", l.refresh),
                ("quit", l.quit),
                ("slider", l.slider),
            ];
            for (name, rect) in rects {
                assert!(
                    rect.left >= 0
                        && rect.top >= 0
                        && rect.right <= l.width
                        && rect.bottom <= l.height
                        && rect.width() > 0
                        && rect.height() > 0,
                    "{name} outside client at scale {scale}: {rect:?}"
                );
            }
            assert!(l.card_sound.bottom <= l.card_device.top);
            assert!(l.card_device.bottom <= l.notice.top);
            assert!(l.notice.bottom <= l.autostart.top);
            assert!(l.autostart.right <= l.refresh.left);
            assert!(l.refresh.right <= l.quit.left);
            assert!(l.badge.left >= l.title.right || l.badge.top >= l.title.bottom);
            assert!(l.title.bottom <= l.subtitle.top);
            assert!(
                l.slider.left >= l.card_sound.left
                    && l.slider.right <= l.card_sound.right
                    && l.slider.top >= l.card_sound.top
                    && l.slider.bottom <= l.card_sound.bottom
            );
            for (name, rect) in [
                ("title", l.title),
                ("subtitle", l.subtitle),
                ("badge", l.badge),
                ("notice", l.notice),
                ("autostart", l.autostart),
                ("refresh", l.refresh),
                ("quit", l.quit),
            ] {
                for (card_name, card) in
                    [("card_sound", l.card_sound), ("card_device", l.card_device)]
                {
                    let overlaps = rect.left < card.right
                        && rect.right > card.left
                        && rect.top < card.bottom
                        && rect.bottom > card.top;
                    assert!(!overlaps, "{name} overlaps {card_name} at scale {scale}");
                }
            }
        }
    }
}
