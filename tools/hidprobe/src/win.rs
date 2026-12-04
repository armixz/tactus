// SPDX-License-Identifier: GPL-2.0-only
//
// Minimal hand-written Win32 bindings (hid.dll, setupapi, kernel32, advapi32) and helpers.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

pub type HANDLE = *mut c_void;
pub type BOOL = i32;
pub const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;

pub const GENERIC_READ: u32 = 0x8000_0000;
pub const GENERIC_WRITE: u32 = 0x4000_0000;
pub const FILE_SHARE_READ: u32 = 1;
pub const FILE_SHARE_WRITE: u32 = 2;
pub const OPEN_EXISTING: u32 = 3;
pub const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
pub const HIDP_STATUS_SUCCESS: i32 = 0x0011_0000;
/// sizeof(HIDP_BUTTON_CAPS) == sizeof(HIDP_VALUE_CAPS)
pub const CAPS_SIZE: usize = 72;

const DIGCF_PRESENT: u32 = 0x02;
const DIGCF_DEVICEINTERFACE: u32 = 0x10;
const ERROR_IO_PENDING: u32 = 997;
const WAIT_OBJECT_0: u32 = 0;
const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
const KEY_READ: u32 = 0x20019;
const RRF_RT_REG_BINARY: u32 = 0x08;

#[repr(C)]
pub struct GUID {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

#[repr(C)]
struct SP_DEVICE_INTERFACE_DATA {
    cbSize: u32,
    guid: GUID,
    flags: u32,
    reserved: usize,
}

#[repr(C)]
pub struct HIDD_ATTRIBUTES {
    pub Size: u32,
    pub VendorID: u16,
    pub ProductID: u16,
    pub VersionNumber: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HIDP_CAPS {
    pub Usage: u16,
    pub UsagePage: u16,
    pub InputReportByteLength: u16,
    pub OutputReportByteLength: u16,
    pub FeatureReportByteLength: u16,
    pub Reserved: [u16; 17],
    pub NumberLinkCollectionNodes: u16,
    pub NumberInputButtonCaps: u16,
    pub NumberInputValueCaps: u16,
    pub NumberInputDataIndices: u16,
    pub NumberOutputButtonCaps: u16,
    pub NumberOutputValueCaps: u16,
    pub NumberOutputDataIndices: u16,
    pub NumberFeatureButtonCaps: u16,
    pub NumberFeatureValueCaps: u16,
    pub NumberFeatureDataIndices: u16,
}

#[repr(C)]
struct OVERLAPPED {
    Internal: usize,
    InternalHigh: usize,
    Offset: u32,
    OffsetHigh: u32,
    hEvent: HANDLE,
}

#[link(name = "hid")]
extern "system" {
    fn HidD_GetHidGuid(guid: *mut GUID);
    pub fn HidD_GetAttributes(h: HANDLE, attr: *mut HIDD_ATTRIBUTES) -> u8;
    pub fn HidD_GetPreparsedData(h: HANDLE, pp: *mut isize) -> u8;
    pub fn HidD_FreePreparsedData(pp: isize) -> u8;
    pub fn HidD_GetProductString(h: HANDLE, buf: *mut c_void, len: u32) -> u8;
    pub fn HidD_GetInputReport(h: HANDLE, buf: *mut c_void, len: u32) -> u8;
    pub fn HidD_GetFeature(h: HANDLE, buf: *mut c_void, len: u32) -> u8;
    pub fn HidD_SetFeature(h: HANDLE, buf: *mut c_void, len: u32) -> u8;
    pub fn HidP_GetCaps(pp: isize, caps: *mut HIDP_CAPS) -> i32;
    pub fn HidP_GetButtonCaps(report_type: i32, caps: *mut u8, len: *mut u16, pp: isize) -> i32;
    pub fn HidP_GetValueCaps(report_type: i32, caps: *mut u8, len: *mut u16, pp: isize) -> i32;
}

#[link(name = "setupapi")]
extern "system" {
    fn SetupDiGetClassDevsW(guid: *const GUID, enumerator: *const u16, hwnd: HANDLE, flags: u32) -> HANDLE;
    fn SetupDiEnumDeviceInterfaces(set: HANDLE, devinfo: *const c_void, guid: *const GUID, index: u32, data: *mut SP_DEVICE_INTERFACE_DATA) -> BOOL;
    fn SetupDiGetDeviceInterfaceDetailW(set: HANDLE, data: *const SP_DEVICE_INTERFACE_DATA, detail: *mut u8, size: u32, required: *mut u32, devinfo: *mut c_void) -> BOOL;
    fn SetupDiDestroyDeviceInfoList(set: HANDLE) -> BOOL;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const c_void, disposition: u32, flags: u32, template: HANDLE) -> HANDLE;
    pub fn CloseHandle(h: HANDLE) -> BOOL;
    pub fn GetLastError() -> u32;
    fn ReadFile(h: HANDLE, buf: *mut u8, len: u32, read: *mut u32, ov: *mut OVERLAPPED) -> BOOL;
    fn CreateEventW(security: *const c_void, manual_reset: BOOL, initial: BOOL, name: *const u16) -> HANDLE;
    fn WaitForSingleObject(h: HANDLE, ms: u32) -> u32;
    fn GetOverlappedResult(h: HANDLE, ov: *mut OVERLAPPED, transferred: *mut u32, wait: BOOL) -> BOOL;
    fn CancelIo(h: HANDLE) -> BOOL;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(key: isize, subkey: *const u16, options: u32, sam: u32, result: *mut isize) -> i32;
    fn RegEnumKeyExW(key: isize, index: u32, name: *mut u16, name_len: *mut u32, reserved: *mut u32, class: *mut u16, class_len: *mut u32, last_write: *mut c_void) -> i32;
    fn RegGetValueW(key: isize, subkey: *const u16, value: *const u16, flags: u32, ty: *mut u32, data: *mut u8, len: *mut u32) -> i32;
    fn RegCloseKey(key: isize) -> i32;
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Device interface paths of every present HID collection.
pub fn hid_device_paths() -> Vec<String> {
    let mut paths = Vec::new();
    unsafe {
        let mut guid: GUID = std::mem::zeroed();
        HidD_GetHidGuid(&mut guid);
        let set = SetupDiGetClassDevsW(&guid, null(), null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if set == INVALID_HANDLE_VALUE {
            return paths;
        }
        let mut index = 0;
        loop {
            let mut data: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            data.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(set, null(), &guid, index, &mut data) == 0 {
                break;
            }
            index += 1;
            let mut required = 0u32;
            SetupDiGetDeviceInterfaceDetailW(set, &data, null_mut(), 0, &mut required, null_mut());
            if required < 6 {
                continue;
            }
            // SP_DEVICE_INTERFACE_DETAIL_DATA_W: u32 cbSize, then the path. u16 alignment is enough.
            let mut buf = vec![0u16; (required as usize + 1) / 2];
            let cb: u32 = if cfg!(target_pointer_width = "64") { 8 } else { 6 };
            buf[0] = cb as u16;
            buf[1] = (cb >> 16) as u16;
            if SetupDiGetDeviceInterfaceDetailW(set, &data, buf.as_mut_ptr().cast(), required, null_mut(), null_mut()) == 0 {
                continue;
            }
            let chars = &buf[2..];
            let len = chars.iter().position(|&c| c == 0).unwrap_or(chars.len());
            paths.push(String::from_utf16_lossy(&chars[..len]));
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    paths
}

/// Read one input report with a timeout. The handle must be opened with FILE_FLAG_OVERLAPPED.
/// Ok(None) = timed out; Err(code) = the read itself failed.
pub fn read_overlapped(h: HANDLE, len: usize, timeout_ms: u32) -> Result<Option<Vec<u8>>, u32> {
    unsafe {
        let event = CreateEventW(null(), 1, 0, null());
        if event.is_null() {
            return Err(GetLastError());
        }
        let mut ov = OVERLAPPED { Internal: 0, InternalHigh: 0, Offset: 0, OffsetHigh: 0, hEvent: event };
        let mut buf = vec![0u8; len];
        let mut read = 0u32;
        let mut result = Ok(None);
        if ReadFile(h, buf.as_mut_ptr(), len as u32, &mut read, &mut ov) != 0 {
            result = Ok(Some(read));
        } else {
            let err = GetLastError();
            if err != ERROR_IO_PENDING {
                result = Err(err);
            } else if WaitForSingleObject(event, timeout_ms) == WAIT_OBJECT_0 {
                result = if GetOverlappedResult(h, &mut ov, &mut read, 0) != 0 { Ok(Some(read)) } else { Err(GetLastError()) };
            } else {
                CancelIo(h);
                // Wait for the cancelled request to finish before the buffer goes away.
                GetOverlappedResult(h, &mut ov, &mut read, 1);
            }
        }
        CloseHandle(event);
        result.map(|r| r.map(|n| { buf.truncate(n as usize); buf }))
    }
}

/// (address, raw SDP record) for every paired Bluetooth device that has a cached HID service record.
pub fn bluetooth_cached_sdp() -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let base = r"SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices";
    unsafe {
        let mut key: isize = 0;
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide(base).as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return out;
        }
        let mut index = 0;
        loop {
            let mut name = [0u16; 64];
            let mut name_len = name.len() as u32;
            if RegEnumKeyExW(key, index, name.as_mut_ptr(), &mut name_len, null_mut(), null_mut(), null_mut(), null_mut()) != 0 {
                break;
            }
            index += 1;
            let addr = String::from_utf16_lossy(&name[..name_len as usize]);
            let sub = wide(&format!(r"{addr}\CachedServices"));
            let value = wide("00010000");
            let mut len = 0u32;
            if RegGetValueW(key, sub.as_ptr(), value.as_ptr(), RRF_RT_REG_BINARY, null_mut(), null_mut(), &mut len) != 0 || len == 0 {
                continue;
            }
            let mut data = vec![0u8; len as usize];
            if RegGetValueW(key, sub.as_ptr(), value.as_ptr(), RRF_RT_REG_BINARY, null_mut(), data.as_mut_ptr(), &mut len) == 0 {
                data.truncate(len as usize);
                out.push((addr, data));
            }
        }
        RegCloseKey(key);
    }
    out
}
