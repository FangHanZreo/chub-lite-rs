//! HID protocol codec for REDMI Desktop Speaker 2 Pro (B03-HID branch).
//!
//! Verified against VID 0x2717 / PID 0xD009 on 2026-12-11.

use std::fmt;

pub const HEADER: [u8; 3] = [0xA5, 0x5A, 0xFC];
pub const FOOTER: u8 = 0x16;

pub const CMD_STATUS: u8 = 0x90;
pub const CMD_LIGHT_EFFECT: u8 = 48;
pub const CMD_LIGHT: u8 = 49;
pub const CMD_LIGHT_TONE: u8 = 50;
pub const CMD_RGB: u8 = 52;
pub const CMD_EQ_INDEX: u8 = 64;
pub const CMD_SOUND_TONE: u8 = 65;
pub const CMD_FACTORY_RESET: u8 = 114;
pub const CMD_RESTART: u8 = 115;
pub const CMD_VOLUME: u8 = 116;
pub const CMD_SLEEP_FLAG: u8 = 128;
pub const CMD_SLEEP_VALUE: u8 = 129;
pub const CMD_STANDBY_FLAG: u8 = 131;
pub const CMD_STANDBY_VALUE: u8 = 132;
pub const CMD_CHANNEL: u8 = 133;
pub const CMD_CHANNEL_PROMPT_FLAG: u8 = 134;
pub const CMD_CHANNEL_PROMPT: u8 = 135;
pub const CMD_AGILITY_FLAG: u8 = 136;
pub const CMD_SYLD_COLOR: u8 = 137;
pub const CMD_COLOR_FLOW: u8 = 138;
pub const CMD_BREATHING: u8 = 139;
pub const CMD_EQ_BANDS: u8 = 140;
pub const CMD_POWER_NOTICE: u8 = 142;
pub const CMD_MIX_CHANNEL: u8 = 143;

pub const CHANNELS: [&str; 4] = ["usb", "bluetooth", "aux", "mix"];

pub const EQ_NAMES: [&str; 5] = ["均衡全频", "强劲低音", "纯净人声", "震撼游戏", "沉浸影院"];

pub const LIGHT_NAMES: [&str; 7] = [
    "未知",
    "拾音律动2.0",
    "时尚霓虹2.0",
    "星空闪烁",
    "梦幻极光2.0",
    "温暖炉火2.0",
    "纯色呼吸2.0",
];

pub fn eq_name(index: u8) -> &'static str {
    EQ_NAMES.get(index as usize).copied().unwrap_or("未知")
}

pub fn light_effect_name(index: u8) -> &'static str {
    LIGHT_NAMES.get(index as usize).copied().unwrap_or("未知")
}

pub const PID_ZH: [u16; 4] = [53251, 53252, 53259, 53260];
pub const PID_EN: [u16; 2] = [53255, 53256];
pub const PID_SUIT: [u16; 2] = [53257, 53258];

pub fn status_query() -> [u8; 8] {
    [0xA5, 0x5A, 0xFC, 0x03, CMD_STATUS, 0x03, 0x00, FOOTER]
}

pub fn set_command(cmd: u8, value: u8) -> [u8; 8] {
    [0xA5, 0x5A, 0xFC, 0x03, cmd, 0x02, value, FOOTER]
}

pub fn eq_bands_command(values: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() + 6);
    out.extend_from_slice(&HEADER);
    out.push((2 + values.len()) as u8);
    out.push(CMD_EQ_BANDS);
    out.push(0x02);
    out.extend_from_slice(values);
    out.push(FOOTER);
    out
}

pub fn volume_to_raw(percent: u8) -> u8 {
    if percent == 100 {
        16
    } else {
        ((percent as f32 / 6.0).round() as u8).min(16)
    }
}

pub fn raw_to_volume(raw: u8) -> u8 {
    if raw == 16 {
        100
    } else {
        raw.saturating_mul(6)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    params: Vec<(u8, Vec<u8>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub &'static str);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for ParseError {}

impl Status {
    pub fn parse(data: &[u8]) -> Result<Self, ParseError> {
        let buf = if data.first() == Some(&0) { &data[1..] } else { data };
        if buf.len() < 7 || buf[..3] != HEADER {
            return Err(ParseError("不是有效的状态响应"));
        }
        let length = buf[3] as usize;
        let start = 6;
        let end = (start + length).min(buf.len());
        let mut params = Vec::new();
        let mut i = start;
        while i + 2 <= end {
            let key = buf[i];
            let size = buf[i + 1] as usize;
            if i + 2 + size > end {
                break;
            }
            let value = buf[i + 2..i + 2 + size].to_vec();
            i += 2 + size;
            if key != 0 {
                params.push((key, value));
            }
        }
        Ok(Status { params })
    }

    pub fn params(&self) -> &[(u8, Vec<u8>)] {
        &self.params
    }

    pub fn get(&self, key: u8) -> Option<&[u8]> {
        self.params
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.as_slice())
    }

    pub fn byte(&self, key: u8) -> Option<u8> {
        self.get(key).and_then(|v| v.first().copied())
    }

    pub fn light_effect(&self) -> Option<u8> {
        self.byte(CMD_LIGHT_EFFECT)
    }

    pub fn light(&self) -> Option<u16> {
        self.byte(CMD_LIGHT).map(|v| v as u16 * 10)
    }

    pub fn rgb(&self) -> Option<bool> {
        self.byte(CMD_RGB).map(|v| v != 0)
    }

    pub fn eq_index(&self) -> Option<u8> {
        self.byte(CMD_EQ_INDEX)
    }

    pub fn volume(&self) -> Option<u8> {
        self.byte(CMD_VOLUME).map(raw_to_volume)
    }

    pub fn sleep(&self) -> Option<(u8, u8)> {
        Some((self.byte(CMD_SLEEP_FLAG)?, self.byte(CMD_SLEEP_VALUE)?))
    }

    pub fn standby(&self) -> Option<(u8, u8)> {
        Some((self.byte(CMD_STANDBY_FLAG)?, self.byte(CMD_STANDBY_VALUE)?))
    }

    pub fn channel(&self) -> Option<usize> {
        self.get(CMD_CHANNEL)
            .and_then(|values| values.iter().position(|v| *v == 2))
    }

    pub fn channel_name(&self) -> Option<&'static str> {
        self.channel().and_then(|i| CHANNELS.get(i).copied())
    }

    pub fn channel_display(&self) -> &'static str {
        match self.channel() {
            Some(0) => "USB",
            Some(1) => "蓝牙",
            Some(2) => "AUX",
            Some(3) => "混合",
            _ => "未知",
        }
    }

    pub fn bands(&self) -> Option<Vec<i16>> {
        self.get(CMD_EQ_BANDS)
            .map(|values| values.iter().map(|v| *v as i16 - 6).collect())
    }

    pub fn firmware(&self) -> (Option<u8>, Option<u8>, Option<u8>) {
        (self.byte(113), self.byte(119), self.byte(120))
    }

    pub fn describe(&self) -> String {
        let yes_no = |v: Option<bool>| match v {
            Some(true) => "开",
            Some(false) => "关",
            None => "?",
        };
        let opt = |v: Option<u8>| v.map(|x| x.to_string()).unwrap_or_else(|| "?".into());
        let (bt, tx, rx) = self.firmware();
        let mut lines = vec![
            format!(
                "EQ 音效 : {}",
                self.eq_index()
                    .map(|value| format!("{} ({})", eq_name(value), value))
                    .unwrap_or_else(|| "?".into())
            ),
            format!(
                "灯效    : {}",
                self.light_effect()
                    .map(|value| format!("{} ({})", light_effect_name(value), value))
                    .unwrap_or_else(|| "?".into())
            ),
            format!(
                "亮度    : {}",
                self.light()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "?".into())
            ),
            format!("RGB     : {}", yes_no(self.rgb())),
            format!("音量    : {}%", opt(self.volume())),
            format!("通道    : {}", self.channel_display()),
            format!(
                "休眠    : {} ({})",
                opt(self.byte(CMD_SLEEP_FLAG)),
                opt(self.byte(CMD_SLEEP_VALUE))
            ),
            format!(
                "待机    : {} ({})",
                opt(self.byte(CMD_STANDBY_FLAG)),
                opt(self.byte(CMD_STANDBY_VALUE))
            ),
            format!(
                "低音炮  : {}",
                if self.byte(121).unwrap_or(0) != 0 {
                    "已连接"
                } else {
                    "未连接"
                }
            ),
            format!("固件    : {} / TX {} / RX {}", opt(bt), opt(tx), opt(rx)),
        ];
        if let Some(bands) = self.bands() {
            lines.push(format!(
                "EQ 十段 : {}",
                bands.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ")
            ));
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_query_bytes() {
        assert_eq!(
            status_query(),
            [0xA5, 0x5A, 0xFC, 0x03, 0x90, 0x03, 0x00, 0x16]
        );
    }

    #[test]
    fn set_command_bytes() {
        assert_eq!(
            set_command(CMD_EQ_INDEX, 1),
            [0xA5, 0x5A, 0xFC, 0x03, 0x40, 0x02, 0x01, 0x16]
        );
    }

    #[test]
    fn volume_conversion() {
        assert_eq!(volume_to_raw(30), 5);
        assert_eq!(volume_to_raw(100), 16);
        assert_eq!(raw_to_volume(5), 30);
        assert_eq!(raw_to_volume(16), 100);
    }

    #[test]
    fn eq_bands_bytes() {
        let command = eq_bands_command(&[6; 10]);
        assert_eq!(&command[..3], &HEADER);
        assert_eq!(command[3], 12);
        assert_eq!(command[4], CMD_EQ_BANDS);
        assert_eq!(*command.last().unwrap(), FOOTER);
    }

    #[test]
    fn parse_tlv() {
        let response = [
            0x00, 0xA5, 0x5A, 0xFC, 0x09, 0x90, 0x03, 0x30, 0x01, 0x01, 0x40, 0x01, 0x02,
            0x74, 0x01, 0x05,
        ];
        let status = Status::parse(&response).unwrap();
        assert_eq!(status.light_effect(), Some(1));
        assert_eq!(status.eq_index(), Some(2));
        assert_eq!(status.volume(), Some(30));
    }

    #[test]
    fn effect_names_match_original_app() {
        assert_eq!(eq_name(0), "均衡全频");
        assert_eq!(eq_name(1), "强劲低音");
        assert_eq!(eq_name(4), "沉浸影院");
        assert_eq!(light_effect_name(1), "拾音律动2.0");
        assert_eq!(light_effect_name(3), "星空闪烁");
        assert_eq!(light_effect_name(6), "纯色呼吸2.0");
        assert_eq!(light_effect_name(0), "未知");
    }

    #[test]
    fn parse_channel() {
        let response = [
            0x00, 0xA5, 0x5A, 0xFC, 0x06, 0x90, 0x03, 0x85, 0x04, 0x02, 0x01, 0x01, 0x01,
        ];
        let status = Status::parse(&response).unwrap();
        assert_eq!(status.channel(), Some(0));
        assert_eq!(status.channel_name(), Some("usb"));
    }
}
