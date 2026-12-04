# Device protocol notes

Facts gathered from the devices' own descriptors (see `m0-findings.md`) and from the Linux kernel drivers
`drivers/hid/hid-magicmouse.c` and `drivers/hid/hid-apple.c` (GPL-2.0). Items marked *(Linux)* have not
yet been verified on our hardware.

## Magic Mouse 2 (Bluetooth VID 0x004C / USB VID 0x05AC, PID 0x0269)

### Enabling multitouch *(Linux)*
- Send feature report `F1 02 01` (report ID `0xF1`). Same bytes over Bluetooth and USB.
- Retry after about 500 ms if it fails; send it again after reconnect and after resume.
- Until this is sent the mouse reports only pointer movement and clicks.

### Input report `0x12` *(Linux)*
- Length: 8 bytes with no fingers, otherwise 14 + 8 x N bytes (N up to 15).
- Byte 1: buttons (bit 0 left, bit 1 right). Bytes 2-3: relative X, signed 16-bit. Bytes 4-5: relative Y.
- Finger records start at byte 14, 8 bytes each:

| Field | Location in the record |
|---|---|
| X | byte 0 plus low nibble of byte 1, signed 12-bit |
| Y | high nibble of byte 1 plus byte 2, signed 12-bit, inverted |
| Touch major / minor | byte 3 / byte 4 |
| Size | low 6 bits of byte 5 |
| Tracking ID | 4 bits across bytes 5-6 |
| Orientation | upper 6 bits of byte 6, minus 32 |
| State | high nibble of byte 7 (0x30 start, 0x40 drag, non-zero = down) |

- Report `0xF7` wraps two reports in one packet.

### Battery
- Report `0x90` in vendor collection FF00:0014: byte 1 flags (charging, fully charged), byte 2 capacity %.
- Bluetooth pushes it unprompted; over USB it must be polled *(Linux)*.

## Magic Keyboard with Touch ID and numeric keypad, 2021 (PID 0x029F)

- Report `0x01` layout: see `m0-findings.md`.
- The Fn layer is applied by the host, not the keyboard: the keyboard sends F1-F12 and an Fn bit *(Linux)*.
- Fn layer for the 2021 models *(Linux)*:

| Key | With Fn | Key | With Fn |
|---|---|---|---|
| F1 / F2 | brightness down / up | F7 / F8 / F9 | previous / play-pause / next |
| F3 | Mission Control | F10 | mute |
| F4 | Spotlight | F11 / F12 | volume down / up |
| F5 | microphone mute | Arrows | PgUp / PgDn / Home / End |
| F6 | sleep | Backspace / Enter | Delete / Insert |

- Battery: same report `0x90` as the mouse.
- Touch ID fingerprint reading: out of scope; no public documentation.
