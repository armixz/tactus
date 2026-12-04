// SPDX-License-Identifier: GPL-2.0-only
//
// HID report descriptor extraction (from a Bluetooth SDP record) and a readable item dump.

use std::collections::BTreeMap;

/// Find the HID report descriptor inside a cached SDP record.
/// Layout: attribute 0x0206 (HIDDescriptorList) = sequence { sequence { uint8 0x22, text <descriptor> } }.
pub fn from_sdp(record: &[u8]) -> Option<Vec<u8>> {
    let attr = record.windows(3).position(|w| w == [0x09, 0x02, 0x06])?;
    let rest = &record[attr + 3..];
    // uint8 (0x08) class descriptor type 0x22 = Report, then a text string header 0x25 (8-bit len) or 0x26 (16-bit len).
    let at = rest.windows(2).position(|w| w == [0x08, 0x22])?;
    let s = &rest[at + 2..];
    let (len, start) = match *s.first()? {
        0x25 => (*s.get(1)? as usize, 2),
        0x26 => (u16::from_be_bytes([*s.get(1)?, *s.get(2)?]) as usize, 3),
        _ => return None,
    };
    s.get(start..start + len).map(<[u8]>::to_vec)
}

fn main_flags(v: u32) -> String {
    format!(
        "{}, {}, {}",
        if v & 1 != 0 { "Const" } else { "Data" },
        if v & 2 != 0 { "Var" } else { "Array" },
        if v & 4 != 0 { "Rel" } else { "Abs" }
    )
}

/// Print every item, indented by collection depth, then a per-report size summary.
pub fn print(desc: &[u8]) {
    let mut i = 0;
    let mut depth = 0usize;
    let (mut size, mut count, mut id) = (0u32, 0u32, 0u32);
    let mut totals: BTreeMap<(u32, &str), u32> = BTreeMap::new();

    while i < desc.len() {
        let prefix = desc[i];
        if prefix == 0xFE {
            // long item: size byte, tag byte, data
            let n = *desc.get(i + 1).unwrap_or(&0) as usize;
            println!("{}Long item ({n} bytes)", "  ".repeat(depth));
            i += 3 + n;
            continue;
        }
        let n = [0usize, 1, 2, 4][(prefix & 3) as usize];
        let ty = (prefix >> 2) & 3;
        let tag = prefix >> 4;
        let Some(data) = desc.get(i + 1..i + 1 + n) else { break };
        let mut raw = [0u8; 4];
        raw[..n].copy_from_slice(data);
        let u = u32::from_le_bytes(raw);
        let s: i32 = match n {
            1 => data[0] as i8 as i32,
            2 => i16::from_le_bytes([data[0], data[1]]) as i32,
            4 => u as i32,
            _ => 0,
        };

        if ty == 0 && tag == 12 {
            depth = depth.saturating_sub(1);
        }
        let text = match (ty, tag) {
            (0, 8) => { *totals.entry((id, "Input")).or_default() += size * count; format!("Input ({})", main_flags(u)) }
            (0, 9) => { *totals.entry((id, "Output")).or_default() += size * count; format!("Output ({})", main_flags(u)) }
            (0, 11) => { *totals.entry((id, "Feature")).or_default() += size * count; format!("Feature ({})", main_flags(u)) }
            (0, 10) => format!("Collection ({})", match u { 0 => "Physical", 1 => "Application", 2 => "Logical", _ => "Other" }),
            (0, 12) => "End Collection".to_string(),
            (1, 0) => format!("Usage Page (0x{u:04X})"),
            (1, 1) => format!("Logical Minimum ({s})"),
            (1, 2) => format!("Logical Maximum ({s})"),
            (1, 3) => format!("Physical Minimum ({s})"),
            (1, 4) => format!("Physical Maximum ({s})"),
            (1, 5) => format!("Unit Exponent ({s})"),
            (1, 6) => format!("Unit (0x{u:X})"),
            (1, 7) => { size = u; format!("Report Size ({u})") }
            (1, 8) => { id = u; format!("Report ID (0x{u:02X})") }
            (1, 9) => { count = u; format!("Report Count ({u})") }
            (1, 10) => "Push".to_string(),
            (1, 11) => "Pop".to_string(),
            (2, 0) => format!("Usage (0x{u:02X})"),
            (2, 1) => format!("Usage Minimum (0x{u:02X})"),
            (2, 2) => format!("Usage Maximum (0x{u:02X})"),
            _ => format!("Item type {ty} tag {tag} (0x{u:X})"),
        };
        println!("{}{text}", "  ".repeat(depth));
        if ty == 0 && tag == 10 {
            depth += 1;
        }
        i += 1 + n;
    }

    println!("\nDeclared report sizes (payload, excluding the report ID byte):");
    for ((id, kind), bits) in totals {
        println!("  {kind:<7} report 0x{id:02X}: {bits} bits = {} bytes", bits.div_ceil(8));
    }
}
