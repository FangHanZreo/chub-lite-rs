mod config;
mod tray;

use std::io::Write;
use std::process::ExitCode;

use chub_hid::{enumerate, Device, VENDOR_ID};
use chub_protocol::{
    set_command, volume_to_raw, CMD_CHANNEL, CMD_EQ_INDEX, CMD_LIGHT_EFFECT, CMD_MIX_CHANNEL,
    CMD_RGB, CMD_SLEEP_FLAG, CMD_SLEEP_VALUE, CMD_STANDBY_FLAG, CMD_STANDBY_VALUE, CMD_VOLUME,
};

use crate::config::Config;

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
    let dry_run = has_flag(&args, "--dry-run");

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
            apply(&[set_command(CMD_EQ_INDEX, index)], dry_run)?;
        }
        "volume" => {
            let percent = parse_u8(require(&args, 1)?)?;
            apply(&[set_command(CMD_VOLUME, volume_to_raw(percent))], dry_run)?;
        }
        "rgb" => {
            let value = match require(&args, 1)? {
                "on" => 1,
                "off" => 0,
                other => return Err(format!("RGB 状态须为 on/off，收到 {other}")),
            };
            if dry_run {
                apply(&[set_command(CMD_RGB, value)], true)?;
                return Ok(());
            }
            let mut device = Device::open_first().map_err(|e| e.to_string())?;
            let status = device.status().map_err(|e| e.to_string())?;
            if status.rgb() == Some(value == 1) {
                println!("RGB 已是{}，未发送命令", if value == 1 { "开" } else { "关" });
                return Ok(());
            }
            device
                .write_command(&set_command(CMD_RGB, value))
                .map_err(|e| e.to_string())?;
            let status = device.status().map_err(|e| e.to_string())?;
            println!("{}", status.describe());
        }
        "light" => {
            let index = parse_u8(require(&args, 1)?)?;
            if !(1..=6).contains(&index) {
                return Err("灯效索引须在 1-6 之间".into());
            }
            apply(&[set_command(CMD_LIGHT_EFFECT, index)], dry_run)?;
        }
        "channel" => {
            let command = match require(&args, 1)? {
                "usb" => set_command(CMD_CHANNEL, 0),
                "bluetooth" => set_command(CMD_CHANNEL, 1),
                "aux" => set_command(CMD_CHANNEL, 2),
                "mix" => set_command(CMD_MIX_CHANNEL, 1),
                other => return Err(format!("未知通道: {other}")),
            };
            apply(&[command], dry_run)?;
        }
        "sleep" => set_timer(CMD_SLEEP_FLAG, CMD_SLEEP_VALUE, require(&args, 1)?, dry_run)?,
        "standby" => set_timer(
            CMD_STANDBY_FLAG,
            CMD_STANDBY_VALUE,
            require(&args, 1)?,
            dry_run,
        )?,
        "set" => {
            let cmd = parse_u8(require(&args, 1)?)?;
            let value = parse_u8(require(&args, 2)?)?;
            if cmd == CMD_RGB {
                return Err("RGB 请使用 rgb 命令（会先校验当前状态）".into());
            }
            apply(&[set_command(cmd, value)], dry_run)?;
        }
        "config" => config_command(&args, dry_run)?,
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

fn config_command(args: &[String], dry_run: bool) -> Result<(), String> {
    let action = require(args, 1)?;
    let path = option(args, "--path");
    match action {
        "save" => {
            let mut device = Device::open_first().map_err(|e| e.to_string())?;
            let status = device.status().map_err(|e| e.to_string())?;
            let config = Config::from_status(&status);
            let target = config.save(path.as_deref()).map_err(|e| e.to_string())?;
            println!("已保存到 {}", target.display());
        }
        "show" => {
            let config = Config::load(path.as_deref()).map_err(|e| e.to_string())?;
            println!("{}", config.describe());
        }
        "restore" => {
            let config = Config::load(path.as_deref()).map_err(|e| e.to_string())?;
            let commands = config.commands();
            if dry_run {
                print_dry_run(&commands);
                return Ok(());
            }
            if !has_flag(args, "--yes") {
                print!("将把保存的配置写回音箱，确认？[y/N] ");
                std::io::stdout().flush().ok();
                let mut answer = String::new();
                std::io::stdin()
                    .read_line(&mut answer)
                    .map_err(|e| e.to_string())?;
                if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
                    println!("已取消");
                    return Ok(());
                }
            }
            let mut device = Device::open_first().map_err(|e| e.to_string())?;
            config::restore(&mut device, &commands).map_err(|e| e.to_string())?;
            let status = device.status().map_err(|e| e.to_string())?;
            println!("已恢复 {} 条命令", commands.len());
            println!("{}", status.describe());
        }
        other => return Err(format!("未知 config 操作: {other}")),
    }
    Ok(())
}

fn apply(commands: &[[u8; 8]], dry_run: bool) -> Result<(), String> {
    let commands: Vec<Vec<u8>> = commands.iter().map(|command| command.to_vec()).collect();
    if dry_run {
        print_dry_run(&commands);
        return Ok(());
    }
    let mut device = Device::open_first().map_err(|e| e.to_string())?;
    for command in &commands {
        device.write_command(command).map_err(|e| e.to_string())?;
    }
    let status = device.status().map_err(|e| e.to_string())?;
    println!("{}", status.describe());
    Ok(())
}

fn print_dry_run(commands: &[Vec<u8>]) {
    println!("dry-run:");
    for command in commands {
        println!("  {}", hex(command));
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn set_timer(flag_cmd: u8, value_cmd: u8, value: &str, dry_run: bool) -> Result<(), String> {
    let minutes = if value.eq_ignore_ascii_case("off") {
        0
    } else {
        parse_u8(value)?
    };
    let mut commands = vec![set_command(flag_cmd, if minutes == 0 { 0 } else { 1 })];
    if minutes > 0 {
        commands.push(set_command(value_cmd, minutes));
    }
    if dry_run {
        let owned = commands.iter().map(|command| command.to_vec()).collect::<Vec<_>>();
        print_dry_run(&owned);
        return Ok(());
    }
    let mut device = Device::open_first().map_err(|e| e.to_string())?;
    for command in &commands {
        device.write_command(command).map_err(|e| e.to_string())?;
    }
    let status = device.status().map_err(|e| e.to_string())?;
    println!("{}", status.describe());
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

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|arg| arg == flag)
}

fn option(args: &[String], name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    let mut index = 0;
    while index < args.len() {
        if args[index] == name {
            return args.get(index + 1).cloned();
        }
        if let Some(value) = args[index].strip_prefix(&prefix) {
            return Some(value.to_string());
        }
        index += 1;
    }
    None
}

fn usage() {
    println!(
        "chubctl {}\n\n\
         用法:\n  \
         chubctl status\n  \
         chubctl devices\n  \
         chubctl eq <0-4> [--dry-run]\n  \
         chubctl light <1-6> [--dry-run]\n  \
         chubctl volume <0-100> [--dry-run]\n  \
         chubctl rgb on|off [--dry-run]\n  \
         chubctl channel usb|bluetooth|aux|mix [--dry-run]\n  \
         chubctl sleep <分钟|off> [--dry-run]\n  \
         chubctl standby <分钟|off> [--dry-run]\n  \
         chubctl set <CMD> <VALUE> [--dry-run]\n  \
         chubctl config save|show|restore [--path FILE] [--dry-run] [--yes]\n  \
         chubctl tray [--smoke|--install-autostart|--remove-autostart]\n",
        env!("CARGO_PKG_VERSION")
    );
}
