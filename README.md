# Tactus (working name)

Open-source Windows support for the Apple Magic Mouse 2 and the Magic Keyboard with Touch ID: smooth
scrolling, gestures, battery level, the Fn layer and key remapping.

**Status: early research. Nothing here is usable yet.**

Not affiliated with or endorsed by Apple. Apple, Magic Mouse and Magic Keyboard are trademarks of Apple Inc.

## Layout

| Folder | Contents |
|---|---|
| `docs/` | Protocol notes and findings |
| `tools/hidprobe/` | Command-line tool that inspects the devices (Rust, no dependencies) |
| `engine/` | Gesture engine (planned) |
| `driver/` | Drivers (planned) |
| `app/` | Tray and settings app (planned) |
| `installer/` | Installer (planned) |

## hidprobe

```
cd tools/hidprobe
cargo build --release
target\release\hidprobe.exe sdp       # real HID descriptors of paired Bluetooth devices
target\release\hidprobe.exe list      # Apple HID collections and whether Windows shares them
target\release\hidprobe.exe battery   # battery level from the vendor collection
```

## Licence

GPL-2.0. See `LICENSE` and `THIRD-PARTY.md`.
