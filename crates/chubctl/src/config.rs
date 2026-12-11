//! Save and restore speaker settings with a small key-value file.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;

use chub_hid::Device;
use chub_protocol::{
    eq_bands_command, set_command, CMD_CHANNEL, CMD_EQ_BANDS, CMD_MIX_CHANNEL, Status,
};

// 52（RGB）不参与恢复：该命令在实机上可能导致固件挂起。
const WRITABLE: &[u8] = &[
    64, 48, 49, 116, 65, 134, 135, 136, 137, 138, 139, 142, 143, 128, 129, 131, 132, 133, 140,
    50,
];

pub struct Config {
    params: BTreeMap<u8, Vec<u8>>,
}

impl Config {
    pub fn from_status(status: &Status) -> Self {
        let mut params = BTreeMap::new();
        for id in WRITABLE {
            if let Some(values) = status.get(*id) {
                params.insert(*id, values.to_vec());
            }
        }
        Config { params }
    }

    pub fn load(path: Option<&str>) -> io::Result<Self> {
        let target = match path {
            Some(value) => PathBuf::from(value),
            None => default_path(),
        };
        let text = fs::read_to_string(&target)?;
        let mut params = BTreeMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let Some(id) = key.trim().strip_prefix("param.") else {
                continue;
            };
            let id: u8 = id
                .parse()
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "无效的参数号"))?;
            let mut values = Vec::new();
            for part in value.split(',') {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                let parsed: u8 = part
                    .parse()
                    .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "无效的参数值"))?;
                values.push(parsed);
            }
            if !values.is_empty() {
                params.insert(id, values);
            }
        }
        Ok(Config { params })
    }

    pub fn save(&self, path: Option<&str>) -> io::Result<PathBuf> {
        let target = match path {
            Some(value) => PathBuf::from(value),
            None => default_path(),
        };
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut text = String::from("# chub-lite config\nversion=1\n");
        for (id, values) in &self.params {
            let joined = values
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
                .join(",");
            text.push_str(&format!("param.{id}={joined}\n"));
        }
        fs::write(&target, text)?;
        Ok(target)
    }

    pub fn describe(&self) -> String {
        self.params
            .iter()
            .map(|(id, values)| {
                format!(
                    "param.{id} = {}",
                    values
                        .iter()
                        .map(|value| value.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn commands(&self) -> Vec<Vec<u8>> {
        let mut commands = Vec::new();
        for id in WRITABLE {
            let Some(values) = self.params.get(id) else {
                continue;
            };
            if *id == CMD_EQ_BANDS {
                commands.push(eq_bands_command(values));
            } else if *id == CMD_CHANNEL {
                if let Some(index) = values.iter().position(|value| *value == 2) {
                    if index == 3 {
                        commands.push(set_command(CMD_MIX_CHANNEL, 1).to_vec());
                    } else {
                        commands.push(set_command(CMD_CHANNEL, index as u8).to_vec());
                    }
                }
            } else if let Some(value) = values.first() {
                commands.push(set_command(*id, *value).to_vec());
            }
        }
        commands
    }
}

pub fn restore(device: &mut Device, commands: &[Vec<u8>]) -> io::Result<()> {
    for command in commands {
        device.write_command(command)?;
    }
    Ok(())
}

fn default_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("chub-lite").join("config.conf")
}
