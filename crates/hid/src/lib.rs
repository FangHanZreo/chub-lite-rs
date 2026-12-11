//! Minimal Win32 HID access with raw FFI (no external crates).

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::ptr;
use std::time::{Duration, Instant};

use chub_protocol::{status_query, Status, CMD_RGB};

type Handle = *mut core::ffi::c_void;
type HdevInfo = *mut core::ffi::c_void;
type Bool = i32;
type Dword = u32;

const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
const GENERIC_READ: Dword = 0x8000_0000;
const GENERIC_WRITE: Dword = 0x4000_0000;
const FILE_SHARE_READ: Dword = 0x0000_0001;
const FILE_SHARE_WRITE: Dword = 0x0000_0002;
const OPEN_EXISTING: Dword = 3;
const DIGCF_PRESENT: Dword = 0x0000_0002;
const DIGCF_DEVICEINTERFACE: Dword = 0x0000_0010;

pub const VENDOR_ID: u16 = 0x2717;
pub const CONTROL_USAGE_PAGE: u16 = 0xFF00;
pub const CONTROL_USAGE: u16 = 0x55AA;
const COMMAND_GAP: Duration = Duration::from_millis(300);
const HIDP_STATUS_SUCCESS: i32 = 0x0011_0000;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct SpDeviceInterfaceData {
    cb_size: Dword,
    interface_class_guid: Guid,
    flags: Dword,
    reserved: usize,
}

#[repr(C)]
struct HidAttributes {
    size: Dword,
    vendor_id: u16,
    product_id: u16,
    version_number: u16,
}

#[repr(C)]
struct HidpCaps {
    usage: u16,
    usage_page: u16,
    input_report_byte_length: u16,
    output_report_byte_length: u16,
    feature_report_byte_length: u16,
    reserved: [u16; 17],
    number_link_collection_nodes: u16,
    number_input_button_caps: u16,
    number_input_value_caps: u16,
    number_input_data_indices: u16,
    number_output_button_caps: u16,
    number_output_value_caps: u16,
    number_output_data_indices: u16,
    number_feature_button_caps: u16,
    number_feature_value_caps: u16,
    number_feature_data_indices: u16,
}

#[link(name = "hid")]
extern "system" {
    fn HidD_GetHidGuid(guid: *mut Guid);
    fn HidD_GetAttributes(handle: Handle, attributes: *mut HidAttributes) -> Bool;
    fn HidD_GetPreparsedData(handle: Handle, preparsed: *mut *mut core::ffi::c_void) -> Bool;
    fn HidD_FreePreparsedData(preparsed: *mut core::ffi::c_void) -> Bool;
    fn HidP_GetCaps(preparsed: *mut core::ffi::c_void, caps: *mut HidpCaps) -> i32;
    fn HidD_GetFeature(handle: Handle, buffer: *mut u8, length: Dword) -> Bool;
    fn HidD_SetFeature(handle: Handle, buffer: *const u8, length: Dword) -> Bool;
    fn HidD_GetInputReport(handle: Handle, buffer: *mut u8, length: Dword) -> Bool;
}

#[link(name = "setupapi")]
extern "system" {
    fn SetupDiGetClassDevsW(
        guid: *const Guid,
        enumerator: *const u16,
        parent: Handle,
        flags: Dword,
    ) -> HdevInfo;
    fn SetupDiEnumDeviceInterfaces(
        info: HdevInfo,
        device_info: *mut core::ffi::c_void,
        guid: *const Guid,
        index: Dword,
        data: *mut SpDeviceInterfaceData,
    ) -> Bool;
    fn SetupDiGetDeviceInterfaceDetailW(
        info: HdevInfo,
        data: *mut SpDeviceInterfaceData,
        detail: *mut core::ffi::c_void,
        detail_size: Dword,
        required: *mut Dword,
        device_info: *mut core::ffi::c_void,
    ) -> Bool;
    fn SetupDiDestroyDeviceInfoList(info: HdevInfo) -> Bool;
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(
        path: *const u16,
        access: Dword,
        share: Dword,
        security: *mut core::ffi::c_void,
        disposition: Dword,
        flags: Dword,
        template: Handle,
    ) -> Handle;
    fn CloseHandle(handle: Handle) -> Bool;
    fn WriteFile(
        handle: Handle,
        buffer: *const u8,
        length: Dword,
        written: *mut Dword,
        overlapped: *mut core::ffi::c_void,
    ) -> Bool;
    fn GetLastError() -> Dword;
}

fn last_error() -> io::Error {
    io::Error::from_raw_os_error(unsafe { GetLastError() } as i32)
}

fn wide_path(path: &str) -> Vec<u16> {
    OsStr::new(path).encode_wide().chain(std::iter::once(0)).collect()
}

fn wide_ptr_to_string(ptr: *const u16) -> String {
    let mut len = 0usize;
    unsafe {
        while *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }
}

#[derive(Debug, Clone)]
pub struct HidInfo {
    pub vid: u16,
    pub pid: u16,
    pub version: u16,
    pub path: String,
    pub usage_page: u16,
    pub usage: u16,
    pub input_length: u16,
    pub output_length: u16,
    pub feature_length: u16,
}

pub fn enumerate() -> io::Result<Vec<HidInfo>> {
    let mut guid = Guid::default();
    unsafe { HidD_GetHidGuid(&mut guid) };
    let info = unsafe {
        SetupDiGetClassDevsW(
            &guid,
            ptr::null(),
            ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    };
    if info == INVALID_HANDLE_VALUE {
        return Err(last_error());
    }

    let mut result = Vec::new();
    let mut index = 0u32;
    loop {
        let mut interface = SpDeviceInterfaceData {
            cb_size: std::mem::size_of::<SpDeviceInterfaceData>() as Dword,
            interface_class_guid: Guid::default(),
            flags: 0,
            reserved: 0,
        };
        let ok = unsafe {
            SetupDiEnumDeviceInterfaces(info, ptr::null_mut(), &guid, index, &mut interface)
        };
        if ok == 0 {
            break;
        }
        index += 1;

        let mut required = 0u32;
        unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                info,
                &mut interface,
                ptr::null_mut(),
                0,
                &mut required,
                ptr::null_mut(),
            );
        }
        if required == 0 {
            continue;
        }

        let mut buffer = vec![0u8; required as usize];
        buffer[0..4].copy_from_slice(&8u32.to_ne_bytes());
        let ok = unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                info,
                &mut interface,
                buffer.as_mut_ptr() as *mut core::ffi::c_void,
                required,
                &mut required,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            continue;
        }
        let path = wide_ptr_to_string(unsafe { buffer.as_ptr().add(4) as *const u16 });

        let wide = wide_path(&path);
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null_mut(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            continue;
        }

        let mut attributes = HidAttributes {
            size: std::mem::size_of::<HidAttributes>() as Dword,
            vendor_id: 0,
            product_id: 0,
            version_number: 0,
        };
        if unsafe { HidD_GetAttributes(handle, &mut attributes) } == 0 {
            unsafe { CloseHandle(handle) };
            continue;
        }

        let mut preparsed: *mut core::ffi::c_void = ptr::null_mut();
        let mut caps = HidpCaps {
            usage: 0,
            usage_page: 0,
            input_report_byte_length: 0,
            output_report_byte_length: 0,
            feature_report_byte_length: 0,
            reserved: [0; 17],
            number_link_collection_nodes: 0,
            number_input_button_caps: 0,
            number_input_value_caps: 0,
            number_input_data_indices: 0,
            number_output_button_caps: 0,
            number_output_value_caps: 0,
            number_output_data_indices: 0,
            number_feature_button_caps: 0,
            number_feature_value_caps: 0,
            number_feature_data_indices: 0,
        };
        let prep_status = unsafe { HidD_GetPreparsedData(handle, &mut preparsed) };
        let caps_ok = prep_status != 0
            && unsafe { HidP_GetCaps(preparsed, &mut caps) } == HIDP_STATUS_SUCCESS;
        if caps_ok {
            result.push(HidInfo {
                vid: attributes.vendor_id,
                pid: attributes.product_id,
                version: attributes.version_number,
                path,
                usage_page: caps.usage_page,
                usage: caps.usage,
                input_length: caps.input_report_byte_length,
                output_length: caps.output_report_byte_length,
                feature_length: caps.feature_report_byte_length,
            });
        }
        if !preparsed.is_null() {
            unsafe { HidD_FreePreparsedData(preparsed) };
        }
        unsafe { CloseHandle(handle) };
    }

    unsafe { SetupDiDestroyDeviceInfoList(info) };
    Ok(result)
}

pub struct Device {
    handle: Handle,
    info: HidInfo,
    last_write: Option<Instant>,
}

impl Device {
    pub fn open_first() -> io::Result<Self> {
        let info = enumerate()?
            .into_iter()
            .find(|d| {
                d.vid == VENDOR_ID
                    && d.usage_page == CONTROL_USAGE_PAGE
                    && d.usage == CONTROL_USAGE
            })
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "未找到音箱控制接口")
            })?;
        let wide = wide_path(&info.path);
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null_mut(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(last_error());
        }
        Ok(Device {
            handle,
            info,
            last_write: None,
        })
    }

    pub fn info(&self) -> &HidInfo {
        &self.info
    }

    pub fn status(&mut self) -> io::Result<Status> {
        let response = self.feature_exchange(&status_query())?;
        Status::parse(&response)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))
    }

    pub fn feature_exchange(&mut self, command: &[u8]) -> io::Result<Vec<u8>> {
        let length = self.info.feature_length as usize;
        if length < command.len() + 1 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Feature 报告长度不足"));
        }
        let mut buffer = vec![0u8; length];
        buffer[1..1 + command.len()].copy_from_slice(command);
        if unsafe { HidD_SetFeature(self.handle, buffer.as_ptr(), length as Dword) } == 0 {
            return Err(last_error());
        }
        let mut response = vec![0u8; length];
        if unsafe { HidD_GetFeature(self.handle, response.as_mut_ptr(), length as Dword) } == 0 {
            return Err(last_error());
        }
        Ok(response)
    }

    pub fn write_command(&mut self, command: &[u8]) -> io::Result<()> {
        if command.len() > 4 && command[4] == CMD_RGB {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "RGB 命令已禁用：会导致音箱固件卡死",
            ));
        }
        if let Some(last) = self.last_write {
            let elapsed = last.elapsed();
            if elapsed < COMMAND_GAP {
                std::thread::sleep(COMMAND_GAP - elapsed);
            }
        }
        let length = self.info.output_length as usize;
        if length < command.len() + 1 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Output 报告长度不足"));
        }
        let mut buffer = vec![0u8; length];
        buffer[1..1 + command.len()].copy_from_slice(command);
        let mut written = 0u32;
        let ok = unsafe {
            WriteFile(
                self.handle,
                buffer.as_ptr(),
                length as Dword,
                &mut written,
                ptr::null_mut(),
            )
        };
        self.last_write = Some(Instant::now());
        if ok == 0 {
            return Err(last_error());
        }
        let mut ack = vec![0u8; self.info.input_length as usize];
        if unsafe {
            HidD_GetInputReport(
                self.handle,
                ack.as_mut_ptr(),
                self.info.input_length as Dword,
            )
        } == 0
        {
            return Err(last_error());
        }
        if &ack[1..1 + command.len()] != command {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "写命令未得到确认",
            ));
        }
        Ok(())
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.handle) };
    }
}
