# M0 findings: what the devices declare, and what that means

Status: **partly complete** (3 December 2026). Descriptor analysis is done. The live tests are blocked
until the third-party filter drivers are removed from the device stacks.

Source of the descriptors: Windows' cached Bluetooth SDP records, read with `hidprobe sdp`. These come
straight from the devices and are not affected by any installed driver.

## Magic Mouse 2 (PID 0x0269), Bluetooth, 135-byte descriptor

| Collection | Report | Declared | Notes |
|---|---|---|---|
| Mouse (0001:0002) | input `0x12` | 7 bytes: 2 buttons, 16-bit X, 16-bit Y, 2 pad | No wheel, no touch fields |
| (same collection) | feature `0x55` | 64 bytes, vendor page FF02 | Purpose unknown |
| Vendor (FF00:0014) | input `0x90` | 2 bytes: 3 flag bits, 8-bit capacity | Battery |

What is **not** declared: the touch data that follows the 7 bytes in report `0x12`, and feature report
`0xF1`, which switches multitouch on.

## Magic Keyboard, Touch ID + numpad (PID 0x029F), Bluetooth, 229-byte descriptor

| Collection | Report | Declared | Notes |
|---|---|---|---|
| Keyboard (0001:0006) | input `0x01` | 9 bytes, see below | |
| (same collection) | output `0x01` | 5 LED bits | |
| (same collection) | feature `0x55` | 64 bytes, vendor page FF02 | Purpose unknown |
| Vendor (FF00:0014) | input `0x90` | 2 bytes | Battery, same layout as the mouse |
| Vendor (FF00:004B) | input `0x20` / `0x21` / `0x22` | 107 / 649 / 62 bytes | Purpose unconfirmed; presumably the Touch ID channel |

Input report `0x01` layout:

| Byte | Content |
|---|---|
| 0 | 8 modifier bits (usages E0-E7) |
| 1 | constant byte, tagged vendor usage FF00:03 |
| 2-7 | six key codes |
| 8 bit 0 | constant |
| 8 bit 1 | vendor usage FF01:03, a data bit - **expected to be Fn** (to confirm by pressing it) |
| 8 bit 2 | consumer usage 0x40 |
| 8 bits 3-7 | padding |

## Conclusions

1. **Mouse scrolling needs a driver.** Touch data rides in the mouse collection, which Windows opens
   exclusively, and beyond the declared length. Expected, now confirmed from the descriptor.
2. **The keyboard's Fn layer needs a driver too.** The Fn candidate bit is inside the keyboard
   collection, which user-mode programs cannot read. The plan's "driverless keyboard" branch is therefore
   closed for Fn. Plain remaps of keys Windows already sees (modifiers, F13-F19) can still be done without
   a driver.
3. **Battery should work with no driver on both devices.** It has its own vendor collection, which
   Windows shares. Not yet verified live.

## Live tests (3 December 2026, Windows built-in driver, no third-party filter)

| Test | Result |
|---|---|
| Collections Windows exposes for the mouse | Exactly as declared: mouse (exclusive) and battery FF00:0014 (shared) |
| `getfeature 0 55` | Works. Feature report `0x55` holds the device's Bluetooth name as UTF-8 |
| `setfeature 0 F1 02 01` (mouse collection) | **Refused by Windows, error 87 (invalid parameter)**, exact length and padded |
| `setfeature 1 F1 02 01` (battery collection) | Refused, error 1 (collection has no feature reports) |
| `battery` (GET_REPORT `0x90`) | Fails, error 121 (timeout): the mouse does not answer a polled request |
| `watch 1` for 40 s in total | No battery report arrived |

### What this means

- **Windows' HID class driver rejects report IDs the descriptor does not declare.** The multitouch
  enable (`0xF1`) therefore cannot be sent from user mode. A driver stacked on top of the HID collection
  (the user-mode route planned for M1) sends its requests through the same class driver and would hit the
  same check. Only a filter underneath the class driver can add `0xF1` to the descriptor or send it
  directly, and over Bluetooth that position is kernel-only.
- **Verdict on the M1 gate: the free user-mode route for mouse touch data is closed**, short of an
  undocumented way around the class driver. Building the spike would very likely only confirm this.
- **Battery without a driver is unproven.** The collection opens, but the mouse neither answers a poll nor
  pushed a report within 40 s. It may push only on connect or when the level changes; needs a longer watch
  that spans a reconnect.

## Still to do

| Test | Command | Blocked by |
|---|---|---|
| Battery push on reconnect / level change | `hidprobe watch 1 600`, switch the mouse off and on | - |
| Confirm the Fn bit | needs a driver below the class driver | driver path decision |
| USB descriptors | `hidprobe list` with each device cabled | Devices must be plugged in |
| Keyboard live collections | `hidprobe list` | Keyboard was not connected during these runs |

## Driverless route: patching the cached Bluetooth record (3 December 2026)

Windows builds a Bluetooth HID device's report layout from the SDP record cached under
`HKLM\SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices\<addr>\CachedServices\00010000`.
Administrators can write that value. `tools/experiments/sdp_patch.py` rewrites the report descriptor
inside the record; `apply_sdp.ps1` writes it and restarts the device's HID stack.
Secure Boot and Memory Integrity stayed on throughout, and no driver was installed.

| Step | Result |
|---|---|
| Add feature report `0xF1` to the battery collection | **Windows picks it up** after a device restart |
| `setfeature F1 02 01` through that collection | **Accepted by the mouse**; reads back as `F1 90 04` |
| Report `0x12` redeclared as a 7-byte vendor report in a shared collection, multitouch on | **Reports reach a normal program**: `12 00 00 00 00 00 00 00` about once a second (idle, no finger) |
| Same, declared as 133 bytes | Nothing arrives, not even the idle reports |
| Declared 7 bytes, mode `F1 02 00` | Accepted; nothing arrived in 15 s (mouse was not being moved) |

### What this means

- The multitouch enable and the raw report stream are reachable **with no driver**. This reopens the free,
  Secure-Boot-on route that the earlier test had closed.
- **Windows drops reports shorter than the declared length.** It does not pad them. The touch report's
  length varies (8 bytes with no finger, 14 + 8 x N with N fingers), and a descriptor can declare only one
  length per report ID, so not every report can get through.
- Still unknown: whether reports **longer** than declared are truncated and delivered, or dropped. If
  truncated, declaring 21 bytes would deliver every report that has at least one finger (pointer motion,
  buttons and the first finger), which is enough for one-finger scrolling.

### Costs of this route, if it works

- Windows no longer sees a mouse, so our app must move the pointer and click. Until the app runs (sign-in
  screen) and on the secure desktop (UAC prompts) the mouse does nothing unless a helper runs there too.
- Reports with no finger on the surface would be dropped, so moving the mouse while holding it only by
  its sides would not move the pointer.
- Two-finger gestures are lost if longer reports are truncated to the first finger.
- Windows may rewrite the cached record on re-pairing; the app would have to re-apply the patch.

### Next test (needs someone at the mouse)

Declare 21 bytes, multitouch on, watch for 30 s while: sliding one finger, sliding two fingers, moving the
mouse with a finger resting on it, and moving it held by the sides only.

## 21-byte trial with a person at the mouse (3 December 2026)

Report `0x12` declared as 21 payload bytes (22 with the ID, the size of a one-finger frame), multitouch
on, watched for 30 s while the mouse was handled.

| Observation | Value |
|---|---|
| Reports received | 314, every one exactly 22 bytes, all ID `0x12` |
| When | 0-2.9 s and 4.2-6.0 s; nothing in the remaining 24 s |
| Finger record | Present and changing: positions, touch size, state nibble 3 (start), 4 (drag, 244 of 314), 5-7 (lift), 0 |
| Pointer motion / button in the same frame | 30 reports, including one left click |
| Rate while a finger moves | about 70-75 reports per second |

### Reading

- **One-finger touch frames reach a normal program with no driver.** Scroll data, pointer motion and
  clicks are all in them.
- The stream stopped the moment the single finger lifted, and nothing arrived while (as far as we know)
  two fingers and a sides-only grip were tried. Together with the earlier result that shorter reports are
  dropped, the simplest explanation is that **Windows passes only reports of exactly the declared
  length**: longer ones are dropped too, not cut down.
- If that holds, this route delivers data only while exactly one contact is on the surface. No finger,
  two fingers, or a palm plus a finger all produce frames of another length and vanish.

Not yet confirmed: what the person was doing in the silent 24 s.

## Single-action trials (3 December 2026)

Same setup as the 21-byte trial (one-finger frame size declared, multitouch on), 15 s each.

| Action | Reports | Rate | Notes |
|---|---|---|---|
| One finger sliding down, repeatedly | 882 | 50-70 per second, no gaps | 28 clean strokes, each about 0.33 s, about 30 samples, about 1,000 units of travel |
| Two fingers sliding sideways | 32 | about 2 per second | Only the instants when a single contact was registered |
| Normal use: moving and clicking with a natural grip | 346 | bursts, otherwise 2 per second | Reports in only 19% of 100 ms slots; 7 left clicks and 216 movement reports seen |

### Verdict on the driverless touch route

- Windows passes only reports whose length equals the declared one. Confirmed for shorter (no finger)
  and for longer (two fingers).
- With the one-finger size declared, a natural grip delivers data about a fifth of the time. The pointer
  would freeze the rest of the time, so this cannot replace the mouse's normal operation.
- One-finger scrolling by itself is fully recoverable (first row), but only by giving up Windows' own
  handling of the mouse, which the third row shows is not acceptable.

Touch scrolling as on macOS therefore still needs a filter below the HID class driver, which over
Bluetooth is a kernel driver.

Practical note: after several record swaps in a row the mouse once failed to reconnect until it was
clicked; a swap restarts the device's HID stack and the mouse must reconnect each time.
