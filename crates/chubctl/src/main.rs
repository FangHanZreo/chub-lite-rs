mod tray;

use std::process::ExitCode;

use chub_hid::{enumerate, Device, VENDOR_ID};
use chub_protocol::{
    set_command, volume_to_raw, CMD_CHANNEL, CMD_EQ_INDEX, CMD_LIGHT_EFFECT, CMD_MIX_CHANNEL,
    CMD_RGB, CMD_SLEEP_FLAG, CMD_SLEEP_VALUE, CMD_STANDBY_FLAG, CMD_STANDBY_VALUE, CMD_VOLUME,
};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("错误: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("help");

    match command {
        "status" | "info" => {
            let mut device = Device::open_first().map_err(|e| e.to_string())?;
            let status = device.status().map_err(|e| e.to_string())?;
            println!("{}", status.describe());
        }
        "devices" => {
            let devices = enumerate().map_err(|e| e.to_string())?;
            for device in devices.iter().filter(|d| d.vid == VENDOR_ID) {
                println!(
                    "VID={:04X} PID={:04X} usage={:04X}/{:04X} in={} out={} feat={}\n  {}",
                    device.vid,
                    device.pid,
                    device.usage_page,
                    device.usage,
                    device.input_length,
                    device.output_length,
                    device.feature_length,
                    device.path
                );
            }
        }
        "eq" => {
            let index = parse_u8(require(&args, 1)?)?;
            if index > 4 {
                return Err("EQ 索引须在 0-4 之间".into());
            }
            write_and_report(set_command(CMD_EQ_INDEX, index))?;
        }
        "volume" => {
            let percent = parse_u8(require(&args, 1)?)?;
            write_and_report(set_command(CMD_VOLUME, volume_to_raw(percent)))?;
        }
        "rgb" => {
            let value = match require(&args, 1)? {
                "on" => 1,
                "off" => 0,
                other => return Err(format!("RGB 状态须为 on/off，收到 {other}")),
            };
            write_and_report(set_command(CMD_RGB, value))?;
        }
        "light" => {
            let index = parse_u8(require(&args, 1)?)?;
            if index > 5 {
                return Err("灯效索引须在 0-5 之间".into());
            }
            write_and_report(set_command(CMD_LIGHT_EFFECT, index))?;
        }
        "channel" => {
            let command = match require(&args, 1)? {
                "usb" => set_command(CMD_CHANNEL, 0),
                "bluetooth" => set_command(CMD_CHANNEL, 1),
                "aux" => set_command(CMD_CHANNEL, 2),
                "mix" => set_command(CMD_MIX_CHANNEL, 1),
                other => return Err(format!("未知通道: {other}")),
            };
            write_and_report(command)?;
        }
        "sleep" => set_timer(CMD_SLEEP_FLAG, CMD_SLEEP_VALUE, require(&args, 1)?)?,
        "standby" => set_timer(CMD_STANDBY_FLAG, CMD_STANDBY_VALUE, require(&args, 1)?)?,
        "set" => {
            let cmd = parse_u8(require(&args, 1)?)?;
            let value = parse_u8(require(&args, 2)?)?;
            write_and_report(set_command(cmd, value))?;
        }
        "tray" => {
            if args.iter().any(|arg| arg == "--install-autostart") {
                tray::install_autostart().map_err(|e| e.to_string())?;
                println!("已写入当前用户开机自启");
            } else if args.iter().any(|arg| arg == "--remove-autostart") {
                tray::remove_autostart().map_err(|e| e.to_string())?;
                println!("已移除开机自启");
            } else if args.iter().any(|arg| arg == "--smoke") {
                tray::smoke().map_err(|e| e.to_string())?;
                println!("托盘初始化正常");
            } else {
                tray::run().map_err(|e| e.to_string())?;
            }
        }
        "help" | "--help" | "-h" => usage(),
        other => {
            usage();
            return Err(format!("未知命令: {other}"));
        }
    }
    Ok(())
}

fn require<'a>(args: &'a [String], index: usize) -> Result<&'a str, String> {
    args.get(index)
        .map(String::as_str)
        .ok_or_else(|| "缺少参数".to_string())
}

fn parse_u8(value: &str) -> Result<u8, String> {
    let parsed = if let Some(hex) = value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
        u8::from_str_radix(hex, 16)
    } else {
        value.parse::<u8>()
    };
    parsed.map_err(|_| format!("无法解析数值: {value}"))
}

fn write_and_report(command: [u8; 8]) -> Result<(), String> {
    let mut device = Device::open_first().map_err(|e| e.to_string())?;
    device.write_command(&command).map_err(|e| e.to_string())?;
    let status = device.status().map_err(|e| e.to_string())?;
    println!("{}", status.describe());
    Ok(())
}

fn set_timer(flag_cmd: u8, value_cmd: u8, value: &str) -> Result<(), String> {
    let minutes = if value.eq_ignore_ascii_case("off") {
        0
    } else {
        parse_u8(value)?
    };
    let mut device = Device::open_first().map_err(|e| e.to_string())?;
    device
        .write_command(&set_command(flag_cmd, if minutes == 0 { 0 } else { 1 }))
        .map_err(|e| e.to_string())?;
    if minutes > 0 {
        device
            .write_command(&set_command(value_cmd, minutes))
            .map_err(|e| e.to_string())?;
    }
    let status = device.status().map_err(|e| e.to_string())?;
    println!("{}", status.describe());
    Ok(())
}

fn usage() {
    println!(
        "chubctl {}\n\n\
         用法:\n  \
         chubctl status\n  \
         chubctl devices\n  \
         chubctl eq <0-4>\n  \
         chubctl light <0-5>\n  \
         chubctl volume <0-100>\n  \
         chubctl rgb on|off\n  \
         chubctl channel usb|bluetooth|aux|mix\n  \
         chubctl sleep <分钟|off>\n  \
         chubctl standby <分钟|off>\n  \
         chubctl set <CMD> <VALUE>\n  \
         chubctl tray [--smoke|--install-autostart|--remove-autostart]\n",
        env!("CARGO_PKG_VERSION")
    );
}
