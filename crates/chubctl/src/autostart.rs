//! Per-user startup entry stored in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
//!
//! The GUI binary (`chub-lite.exe`) is preferred so logging in never opens a
//! console window. Only when no GUI sibling exists do we fall back to
//! `chubctl.exe tray`.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

type Hkey = *mut core::ffi::c_void;

const HKEY_CURRENT_USER: Hkey = 0x80000001usize as Hkey;
const KEY_QUERY_VALUE: u32 = 0x0001;
const KEY_SET_VALUE: u32 = 0x0002;
const REG_SZ: u32 = 1;
const ERROR_FILE_NOT_FOUND: i32 = 2;
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "chub-lite";
const GUI_BINARY: &str = "chub-lite.exe";

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(
        key: Hkey,
        sub_key: *const u16,
        options: u32,
        desired: u32,
        result: *mut Hkey,
    ) -> i32;
    fn RegQueryValueExW(
        key: Hkey,
        value_name: *const u16,
        reserved: *mut u32,
        kind: *mut u32,
        data: *mut u8,
        data_len: *mut u32,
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

fn open_run_key(access: u32) -> io::Result<Hkey> {
    let sub_key = wide(RUN_KEY);
    let mut key: Hkey = std::ptr::null_mut();
    let status = unsafe {
        RegOpenKeyExW(HKEY_CURRENT_USER, sub_key.as_ptr(), 0, access, &mut key)
    };
    if status != 0 {
        Err(io::Error::from_raw_os_error(status))
    } else {
        Ok(key)
    }
}

/// Whether the current user's `Run` key contains a non-empty `chub-lite` entry.
pub fn is_enabled() -> io::Result<bool> {
    let key = match open_run_key(KEY_QUERY_VALUE) {
        Ok(key) => key,
        Err(error) if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND) => return Ok(false),
        Err(error) => return Err(error),
    };
    let name = wide(VALUE_NAME);
    let mut kind = 0u32;
    let mut length = 0u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            std::ptr::null_mut(),
            &mut length,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        unsafe { RegCloseKey(key) };
        return Ok(false);
    }
    if status != 0 {
        unsafe { RegCloseKey(key) };
        return Err(io::Error::from_raw_os_error(status));
    }
    if kind != REG_SZ || length < 2 {
        unsafe { RegCloseKey(key) };
        return Ok(false);
    }
    let mut buffer = vec![0u8; length as usize];
    let mut actual = length;
    let status = unsafe {
        RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            buffer.as_mut_ptr(),
            &mut actual,
        )
    };
    unsafe { RegCloseKey(key) };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status));
    }
    if kind != REG_SZ || actual < 2 {
        return Ok(false);
    }
    let units = actual as usize / 2;
    let mut value = Vec::with_capacity(units);
    for chunk in buffer[..units * 2].chunks_exact(2) {
        value.push(u16::from_le_bytes([chunk[0], chunk[1]]));
    }
    let text = String::from_utf16_lossy(&value);
    let text = text.trim_matches('\0').trim();
    Ok(!text.is_empty())
}

/// Build the quoted `Run` command for `current`.
///
/// When `gui_exists` is true the sibling `chub-lite.exe` is registered without
/// arguments; otherwise the current executable is registered with `tray`.
fn command_for(current: &Path, gui_exists: bool) -> String {
    let (executable, tray_argument) = if gui_exists {
        (current.with_file_name(GUI_BINARY), false)
    } else {
        (current.to_path_buf(), true)
    };
    format!(
        "\"{}\"{}",
        executable.display(),
        if tray_argument { " tray" } else { "" }
    )
}

fn autostart_command() -> io::Result<String> {
    let current = std::env::current_exe()?;
    let gui_exists = current.with_file_name(GUI_BINARY).is_file();
    Ok(command_for(&current, gui_exists))
}

/// Enable or disable the per-user startup entry.
pub fn set_enabled(enabled: bool) -> io::Result<()> {
    if enabled {
        let command = autostart_command()?;
        let value = wide(&command);
        let key = open_run_key(KEY_SET_VALUE)?;
        let name = wide(VALUE_NAME);
        let status = unsafe {
            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr() as *const u8,
                (value.len() * 2) as u32,
            )
        };
        unsafe { RegCloseKey(key) };
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status));
        }
        Ok(())
    } else {
        let key = match open_run_key(KEY_SET_VALUE) {
            Ok(key) => key,
            Err(error) if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND) => return Ok(()),
            Err(error) => return Err(error),
        };
        let name = wide(VALUE_NAME);
        let status = unsafe { RegDeleteValueW(key, name.as_ptr()) };
        unsafe { RegCloseKey(key) };
        if status != 0 && status != ERROR_FILE_NOT_FOUND {
            return Err(io::Error::from_raw_os_error(status));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::command_for;
    use std::path::Path;

    #[test]
    fn prefers_sibling_gui_without_arguments() {
        let current = Path::new(r"C:\Program Files\chub-lite\chubctl.exe");
        assert_eq!(
            command_for(current, true),
            "\"C:\\Program Files\\chub-lite\\chub-lite.exe\""
        );
    }

    #[test]
    fn falls_back_to_cli_with_tray_argument() {
        let current = Path::new(r"C:\Program Files\chub-lite\chubctl.exe");
        assert_eq!(
            command_for(current, false),
            "\"C:\\Program Files\\chub-lite\\chubctl.exe\" tray"
        );
    }
}
