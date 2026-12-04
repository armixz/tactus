// SPDX-License-Identifier: GPL-2.0-only
//
// hidprobe - inspect Apple HID devices on Windows.
//
//   hidprobe list [--all]            HID collections, access mode and report layout
//   hidprobe sdp                     true report descriptors from the Bluetooth SDP cache
//   hidprobe battery                 try to read battery from vendor collections
//   hidprobe get <index> <id>        GET_REPORT (input) for a report ID
//   hidprobe getfeature <index> <id> GET_REPORT (feature) for a report ID
//   hidprobe watch <index> [secs]    hex-dump input reports from one collection
//   hidprobe setfeature <index> <hex bytes...>   SET_REPORT (feature); first byte is the report ID
//
// <index> is the number printed by `list`. <id> and bytes are hex.

#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

mod descriptor;
mod win;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use win::*;

const APPLE_BT_VID: u16 = 0x004C;
const APPLE_USB_VID: u16 = 0x05AC;

struct Collection {
    path: String,
    vid: u16,
    pid: u16,
    product: String,
    caps: HIDP_CAPS,
    /// true if Windows let us open it for read/write (not an exclusive mouse/keyboard collection)
    readable: bool,
    fields: Vec<Field>,
}

struct Field {
    kind: &'static str, // Input / Output / Feature
    report_id: u8,
    usage_page: u16,
    usage_min: u16,
    usage_max: u16,
    bit_size: u16,
    count: u16,
    is_button: bool,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

fn parse_hex_byte(s: &str) -> Option<u8> {
    u8::from_str_radix(s.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
}

fn read_fields(pp: isize, caps: &HIDP_CAPS) -> Vec<Field> {
    let mut out = Vec::new();
    let kinds: [(&'static str, i32, u16, u16); 3] = [
        ("Input", 0, caps.NumberInputButtonCaps, caps.NumberInputValueCaps),
        ("Output", 1, caps.NumberOutputButtonCaps, caps.NumberOutputValueCaps),
        ("Feature", 2, caps.NumberFeatureButtonCaps, caps.NumberFeatureValueCaps),
    ];
    let u16at = |b: &[u8], o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    for (kind, rt, nbtn, nval) in kinds {
        if nbtn > 0 {
            let mut buf = vec![0u8; CAPS_SIZE * nbtn as usize];
            let mut n = nbtn;
            if unsafe { HidP_GetButtonCaps(rt, buf.as_mut_ptr(), &mut n, pp) } == HIDP_STATUS_SUCCESS {
                for c in buf.chunks(CAPS_SIZE).take(n as usize) {
                    let is_range = c[12] != 0;
                    let umin = u16at(c, 56);
                    let umax = if is_range { u16at(c, 58) } else { umin };
                    let count = u16at(c, 16);
                    out.push(Field {
                        kind,
                        report_id: c[2],
                        usage_page: u16at(c, 0),
                        usage_min: umin,
                        usage_max: umax,
                        bit_size: 1,
                        count: if count > 0 { count } else { umax - umin + 1 },
                        is_button: true,
                    });
                }
            }
        }
        if nval > 0 {
            let mut buf = vec![0u8; CAPS_SIZE * nval as usize];
            let mut n = nval;
            if unsafe { HidP_GetValueCaps(rt, buf.as_mut_ptr(), &mut n, pp) } == HIDP_STATUS_SUCCESS {
                for c in buf.chunks(CAPS_SIZE).take(n as usize) {
                    let is_range = c[12] != 0;
                    let umin = u16at(c, 56);
                    out.push(Field {
                        kind,
                        report_id: c[2],
                        usage_page: u16at(c, 0),
                        usage_min: umin,
                        usage_max: if is_range { u16at(c, 58) } else { umin },
                        bit_size: u16at(c, 18),
                        count: u16at(c, 20),
                        is_button: false,
                    });
                }
            }
        }
    }
    out
}

/// Open for read/write if Windows allows it, otherwise fall back to an info-only handle.
fn open(path: &str) -> Option<(HANDLE, bool)> {
    let w = wide(path);
    unsafe {
        let h = CreateFileW(
            w.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            std::ptr::null_mut(),
        );
        if h != INVALID_HANDLE_VALUE {
            return Some((h, true));
        }
        let h = CreateFileW(
            w.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h != INVALID_HANDLE_VALUE {
            return Some((h, false));
        }
    }
    None
}

fn enumerate(all: bool) -> Vec<Collection> {
    let mut out = Vec::new();
    for path in hid_device_paths() {
        let Some((h, readable)) = open(&path) else { continue };
        unsafe {
            let mut attr = HIDD_ATTRIBUTES { Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32, VendorID: 0, ProductID: 0, VersionNumber: 0 };
            if HidD_GetAttributes(h, &mut attr) == 0 {
                CloseHandle(h);
                continue;
            }
            if !all && attr.VendorID != APPLE_BT_VID && attr.VendorID != APPLE_USB_VID {
                CloseHandle(h);
                continue;
            }
            let mut name = [0u16; 127];
            let product = if HidD_GetProductString(h, name.as_mut_ptr().cast(), (name.len() * 2) as u32) != 0 {
                let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                String::from_utf16_lossy(&name[..len])
            } else {
                String::new()
            };
            let mut pp: isize = 0;
            let mut caps: HIDP_CAPS = std::mem::zeroed();
            let mut fields = Vec::new();
            if HidD_GetPreparsedData(h, &mut pp) != 0 {
                if HidP_GetCaps(pp, &mut caps) == HIDP_STATUS_SUCCESS {
                    fields = read_fields(pp, &caps);
                }
                HidD_FreePreparsedData(pp);
            }
            CloseHandle(h);
            out.push(Collection { path, vid: attr.VendorID, pid: attr.ProductID, product, caps, readable, fields });
        }
    }
    out.sort_by(|a, b| (a.pid, &a.path).cmp(&(b.pid, &b.path)));
    out
}

fn cmd_list(all: bool) {
    let cols = enumerate(all);
    if cols.is_empty() {
        println!("No Apple HID collections found. Are the devices connected?");
        return;
    }
    for (i, c) in cols.iter().enumerate() {
        println!("[{i}] {}  VID {:04X} PID {:04X}", if c.product.is_empty() { "(no name)" } else { &c.product }, c.vid, c.pid);
        println!("    usage page {:04X} usage {:04X}   access: {}", c.caps.UsagePage, c.caps.Usage,
            if c.readable { "read/write (shared)" } else { "info only (Windows holds it exclusively)" });
        println!("    report bytes: input {} output {} feature {}", c.caps.InputReportByteLength, c.caps.OutputReportByteLength, c.caps.FeatureReportByteLength);
        println!("    path: {}", c.path);
        // bits per (kind, report id)
        let mut totals: BTreeMap<(&str, u8), u32> = BTreeMap::new();
        for f in &c.fields {
            *totals.entry((f.kind, f.report_id)).or_default() += f.bit_size as u32 * f.count as u32;
            let usage = if f.usage_min == f.usage_max { format!("{:04X}", f.usage_min) } else { format!("{:04X}-{:04X}", f.usage_min, f.usage_max) };
            println!("      {:<7} id {:02X}  page {:04X} usage {:<9} {:>2} bit x {:<3} {}", f.kind, f.report_id, f.usage_page, usage, f.bit_size, f.count, if f.is_button { "button" } else { "value" });
        }
        for ((kind, id), bits) in totals {
            println!("      = {kind} report {id:02X}: {bits} data bits declared (padding not counted)");
        }
        println!();
    }
}

fn cmd_sdp() {
    let devices = bluetooth_cached_sdp();
    let mut found = false;
    for (addr, record) in devices {
        let Some(desc) = descriptor::from_sdp(&record) else { continue };
        found = true;
        println!("=== Bluetooth device {addr}: HID report descriptor, {} bytes ===", desc.len());
        println!("{}", hex(&desc));
        println!();
        descriptor::print(&desc);
        println!();
    }
    if !found {
        println!("No cached Bluetooth HID descriptors found.");
    }
}

/// `need_read`: reading input reports needs a shared handle; GET/SET_REPORT ioctls work on an info-only one.
fn pick(index: &str, need_read: bool) -> Option<(Collection, HANDLE)> {
    let i: usize = index.parse().ok()?;
    let c = enumerate(false).into_iter().nth(i)?;
    let (h, readable) = open(&c.path)?;
    if !readable && need_read {
        println!("Collection [{i}] is held exclusively by Windows (mouse or keyboard); reports cannot be read from user mode.");
        unsafe { CloseHandle(h) };
        return None;
    }
    Some((c, h))
}

fn get_report(h: HANDLE, len: u16, id: u8, feature: bool) -> Result<Vec<u8>, u32> {
    let mut buf = vec![0u8; (len as usize).max(2)];
    buf[0] = id;
    let ok = unsafe {
        if feature { HidD_GetFeature(h, buf.as_mut_ptr().cast(), buf.len() as u32) } else { HidD_GetInputReport(h, buf.as_mut_ptr().cast(), buf.len() as u32) }
    };
    if ok != 0 { Ok(buf) } else { Err(unsafe { GetLastError() }) }
}

fn cmd_get(index: &str, id: &str, feature: bool) {
    let (Some((c, h)), Some(id)) = (pick(index, false), parse_hex_byte(id)) else {
        println!("usage: hidprobe {} <index> <hex report id>", if feature { "getfeature" } else { "get" });
        return;
    };
    let len = if feature { c.caps.FeatureReportByteLength } else { c.caps.InputReportByteLength };
    match get_report(h, len, id, feature) {
        Ok(b) => println!("report {id:02X}: {}", hex(&b)),
        Err(e) => println!("report {id:02X}: failed, Windows error {e}"),
    }
    unsafe { CloseHandle(h) };
}

fn cmd_battery() {
    let cols = enumerate(false);
    let mut tried = false;
    for (i, c) in cols.iter().enumerate() {
        // Any shared collection that declares an input report is a candidate.
        if !c.readable || c.caps.InputReportByteLength == 0 {
            continue;
        }
        let ids: Vec<u8> = {
            let mut v: Vec<u8> = c.fields.iter().filter(|f| f.kind == "Input").map(|f| f.report_id).collect();
            v.sort();
            v.dedup();
            v
        };
        let Some((h, _)) = open(&c.path) else { continue };
        for id in ids {
            tried = true;
            match get_report(h, c.caps.InputReportByteLength, id, false) {
                Ok(b) => {
                    println!("[{i}] PID {:04X} page {:04X} usage {:04X} report {id:02X}: {}", c.pid, c.caps.UsagePage, c.caps.Usage, hex(&b));
                    if id == 0x90 && b.len() >= 3 {
                        println!("     -> Apple battery report: flags {:02X} (bit0 charging, bit1 full), capacity {}%", b[1], b[2]);
                    }
                }
                Err(e) => println!("[{i}] PID {:04X} report {id:02X}: GET_REPORT failed, Windows error {e}", c.pid),
            }
        }
        unsafe { CloseHandle(h) };
    }
    if !tried {
        println!("No shared collection with an input report was found; battery is not readable without a driver.");
    }
}

fn cmd_watch(index: &str, secs: u64) {
    let Some((c, h)) = pick(index, true) else {
        println!("usage: hidprobe watch <index> [seconds]");
        return;
    };
    let len = c.caps.InputReportByteLength as usize;
    if len == 0 {
        println!("Collection has no input reports.");
        return;
    }
    println!("Watching PID {:04X} page {:04X} usage {:04X} for {secs}s (input report length {len})...", c.pid, c.caps.UsagePage, c.caps.Usage);
    let start = Instant::now();
    let deadline = start + Duration::from_secs(secs);
    let mut count = 0u32;
    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now()).as_millis().min(1000) as u32;
        match read_overlapped(h, len, left) {
            Ok(Some(b)) => {
                count += 1;
                println!("{:>8.3}s  {}", start.elapsed().as_secs_f64(), hex(&b));
            }
            Ok(None) => {}
            Err(e) => {
                println!("{:>8.3}s  read failed, Windows error {e}", start.elapsed().as_secs_f64());
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
    println!("{count} reports.");
    unsafe { CloseHandle(h) };
}

fn cmd_setfeature(index: &str, bytes: &[String]) {
    let parsed: Option<Vec<u8>> = bytes.iter().map(|s| parse_hex_byte(s)).collect();
    let (Some((c, h)), Some(mut data)) = (pick(index, false), parsed.filter(|v| !v.is_empty())) else {
        println!("usage: hidprobe setfeature <index> <hex bytes...>   (first byte is the report ID)");
        return;
    };
    println!("Sending feature report to PID {:04X}: {}", c.pid, hex(&data));
    // First try the exact length, then padded to the declared feature length.
    let mut ok = unsafe { HidD_SetFeature(h, data.as_mut_ptr().cast(), data.len() as u32) };
    let mut err = unsafe { GetLastError() };
    if ok == 0 && (c.caps.FeatureReportByteLength as usize) > data.len() {
        println!("  exact length refused (Windows error {err}); retrying padded to {} bytes", c.caps.FeatureReportByteLength);
        data.resize(c.caps.FeatureReportByteLength as usize, 0);
        ok = unsafe { HidD_SetFeature(h, data.as_mut_ptr().cast(), data.len() as u32) };
        err = unsafe { GetLastError() };
    }
    if ok != 0 { println!("  accepted") } else { println!("  refused, Windows error {err}") }
    unsafe { CloseHandle(h) };
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
    match a(0) {
        "list" => cmd_list(a(1) == "--all"),
        "paths" => {
            // Diagnostic: every HID interface path and whether it can be opened at all.
            for p in hid_device_paths() {
                match open(&p) {
                    Some((h, rw)) => {
                        unsafe { CloseHandle(h) };
                        println!("{}  {p}", if rw { "rw  " } else { "info" });
                    }
                    None => println!("FAIL({})  {p}", unsafe { GetLastError() }),
                }
            }
        }
        "sdp" => cmd_sdp(),
        "battery" => cmd_battery(),
        "get" => cmd_get(a(1), a(2), false),
        "getfeature" => cmd_get(a(1), a(2), true),
        "watch" => cmd_watch(a(1), a(2).parse().unwrap_or(10)),
        "setfeature" => cmd_setfeature(a(1), args.get(2..).unwrap_or(&[])),
        _ => {
            println!("hidprobe - inspect Apple HID devices on Windows\n");
            println!("  hidprobe list [--all]             collections, access mode, report layout");
            println!("  hidprobe sdp                      true descriptors from the Bluetooth SDP cache");
            println!("  hidprobe battery                  read battery from shared vendor collections");
            println!("  hidprobe get <index> <id>         GET_REPORT (input)");
            println!("  hidprobe getfeature <index> <id>  GET_REPORT (feature)");
            println!("  hidprobe watch <index> [secs]     hex-dump input reports");
            println!("  hidprobe setfeature <index> <hex bytes...>");
        }
    }
}
