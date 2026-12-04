# SPDX-License-Identifier: GPL-2.0-only
"""
Experiment: rewrite the HID report descriptor inside a cached Bluetooth SDP record.

Windows keeps each paired device's SDP records under
  HKLM\\SYSTEM\\CurrentControlSet\\Services\\BTHPORT\\Parameters\\Devices\\<addr>\\CachedServices
If the HID class driver builds its report layout from that cache, a patched record lets us declare
reports the device really sends but does not advertise, with no driver.

  python sdp_patch.py <original.bin> <patched.bin> <mode>

Modes:
  f1      add feature report 0xF1 (2 bytes) to the battery collection; mouse collection untouched
  touch   f1, plus turn input report 0x12 into a 133-byte vendor report in a shared collection
          (Windows then no longer sees a mouse; an app must move the pointer)
  touchN  same with N payload bytes, e.g. touch7 = the 7 bytes the mouse declares itself
"""
import sys


def parse(buf, pos=0):
    """Parse one SDP data element. Returns (node, next_pos). node = [type, size_index, payload]."""
    head = buf[pos]
    dtype, sidx = head >> 3, head & 7
    pos += 1
    if dtype == 0:
        length = 0
    elif sidx < 5:
        length = 1 << sidx
    else:
        n = 1 << (sidx - 5)
        length = int.from_bytes(buf[pos:pos + n], "big")
        pos += n
    data = buf[pos:pos + length]
    if dtype in (6, 7):  # sequence / alternative: payload is a list of elements
        kids, p = [], 0
        while p < len(data):
            kid, p = parse(data, p)
            kids.append(kid)
        return [dtype, sidx, kids], pos + length
    return [dtype, sidx, bytes(data)], pos + length


def build(node):
    dtype, sidx, payload = node
    data = b"".join(build(k) for k in payload) if isinstance(payload, list) else payload
    if dtype == 0:
        return bytes([0])
    if sidx < 5 and dtype not in (4, 6, 7, 8):
        return bytes([dtype << 3 | sidx]) + data
    # variable-length forms: keep the original width unless the new length no longer fits
    sidx = max(sidx, 5)
    while len(data) >= 1 << (8 * (1 << (sidx - 5))):
        sidx += 1
    return bytes([dtype << 3 | sidx]) + len(data).to_bytes(1 << (sidx - 5), "big") + data


def find_descriptor(node):
    """The report descriptor is the text string that follows uint8 0x22 inside attribute 0x0206."""
    if not isinstance(node[2], list):
        return None
    kids = node[2]
    for i in range(len(kids) - 1):
        if kids[i][0] == 1 and kids[i][2] == b"\x22" and kids[i + 1][0] == 4:
            return kids[i + 1]
    for k in kids:
        hit = find_descriptor(k)
        if hit:
            return hit
    return None


# Feature report 0xF1, two vendor bytes. Goes inside the battery collection (FF00:0014).
FEATURE_F1 = bytes.fromhex(
    "85F1"      # Report ID 0xF1
    "0600FF"    # Usage Page 0xFF00
    "09F1"      # Usage 0xF1
    "1500"      # Logical Minimum 0
    "26FF00"    # Logical Maximum 255
    "7508"      # Report Size 8
    "9502"      # Report Count 2
    "B102"      # Feature (Data, Var, Abs)
)

# Replacement for the whole mouse collection: report 0x12 as 133 opaque bytes (14 + 8 x 15 - 1 for the ID),
# plus the original 64-byte feature report 0x55, in a vendor collection Windows will share.
TOUCH_COLLECTION_HEX = (
    "0600FF"    # Usage Page 0xFF00
    "0912"      # Usage 0x12
    "A101"      # Collection (Application)
    "8512"      #   Report ID 0x12
    "0912"      #   Usage 0x12
    "1500"      #   Logical Minimum 0
    "26FF00"    #   Logical Maximum 255
    "7508"      #   Report Size 8
    "95%02X"    #   Report Count (payload bytes)
    "8102"      #   Input (Data, Var, Abs)
    "0602FF"    #   Usage Page 0xFF02
    "0955"      #   Usage 0x55
    "8555"      #   Report ID 0x55
    "9540"      #   Report Count 64
    "B1A2"      #   Feature (Data, Var, Abs, NoPreferred, Volatile)
    "C0"        # End Collection
)


def patch(desc, mode):
    battery = desc.rfind(bytes.fromhex("0600FF0914A101"))
    if battery < 0 or desc[-1] != 0xC0:
        raise SystemExit("descriptor does not look like the expected Apple layout")
    out = desc[:-1] + FEATURE_F1 + b"\xC0"
    if mode.startswith("touch"):
        count = int(mode[5:] or 133)
        out = bytes.fromhex(TOUCH_COLLECTION_HEX % count) + out[battery:]
    return out


def main():
    if len(sys.argv) != 4 or not (sys.argv[3] == "f1" or sys.argv[3].startswith("touch")):
        raise SystemExit(__doc__)
    record = open(sys.argv[1], "rb").read()
    root, end = parse(record)
    if end != len(record) or build(root) != record:
        raise SystemExit("could not round-trip the SDP record; refusing to patch")
    node = find_descriptor(root)
    if node is None:
        raise SystemExit("no HID report descriptor found in the record")
    old = node[2]
    node[2] = patch(old, sys.argv[3])
    patched = build(root)
    open(sys.argv[2], "wb").write(patched)
    print(f"descriptor {len(old)} -> {len(node[2])} bytes, record {len(record)} -> {len(patched)} bytes")
    print("new descriptor:", node[2].hex(" ").upper())


if __name__ == "__main__":
    main()
