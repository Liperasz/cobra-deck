# Redragon M711 Cobra configuration protocol

This document describes how the mouse stores its settings and how a program changes them.
It comes from reverse engineering the official Windows configurator (`RDCfg.exe`, the "REDRAGON Gaming Mouse" package) with Ghidra, and every part used by cobra-deck was checked on a real mouse.

## Device

| | |
|---|---|
| USB id | `04d9:fc30` (Holtek) |
| Interfaces | 0 = mouse, 1 = keyboard (for key actions and macros), 2 = vendor + consumer keys |
| Settings | feature reports on interface 2 (on Linux, the `hidraw` node whose report descriptor declares report id 2) |

The vendor collection of interface 2 (usage page `0xffa0`) has these feature reports:

| Report id | Size (with the id byte) | Used for |
|---|---|---|
| 2 | 16 | short commands and writes of up to 8 bytes |
| 3 | 64 | reads and writes of up to 56 bytes |
| 4 | 256 | macro writes (200 bytes) |
| 5, 6 | 1024, 2048 | not used by the official app for this mouse |

The official app talks to the mouse through hidapi (`hid_send_feature_report`). On Linux the same thing is the `HIDIOCSFEATURE` / `HIDIOCGFEATURE` ioctls on the hidraw node, so no kernel driver has to be detached.

## Command format

Every report starts with the same 8-byte header:

| Byte | Meaning |
|---|---|
| 0 | report id |
| 1 | command |
| 2 | address, low byte |
| 3 | address, high byte |
| 4 | data length |
| 5-7 | 0 |
| 8.. | data |

| Command | Meaning |
|---|---|
| `f5` | session: data byte at position 2 is `00` to start, `01` to end |
| `f3` | write `length` bytes at `address` |
| `f2` | read `length` bytes at `address`; then get the same report id to receive them, the data starting at byte 8 |
| `f1` | reload: `02 f1 02 <flag>` tells the mouse a group of settings changed |

Reload flags, as the official app sends them after a full write: `04`, `01` (profile), `02` (DPI), `08` (polling rate and lighting), `10` (buttons).

A full update is: `f5 00`, the writes, the reload flags, then `f5 01`. A 10 ms pause between reports is enough.

## Memory map

Five profiles have the base addresses `0x0040`, `0x0100`, `0x01b0`, `0x0260` and `0x0310`.

| Address | Size | Meaning |
|---|---|---|
| `0x0020 + 2·p` | 2 | scroll speed of profile p (first byte) |
| `0x002c` | 2 | active profile, 0-4 (first byte) |
| `0x0032 + 2·p` | 2 | polling rate of profile p (first byte): `08` 125 Hz, `04` 250 Hz, `02` 500 Hz, `01` 1000 Hz |
| base + 2 | 1 | DPI level the profile starts on, 0-4 |
| base + 4 + 6·l | 5 | DPI level l: `enabled, x code, x flag, y code, y flag` |
| base + 0x42 + 4·b | 4 | action of button b (see below) |
| `0x0448 + 8·p` | 1 | unknown, `80` (left alone) |
| `0x0449 + 8·p` | 7 | lighting of profile p: `R, G, B, mode, 9 - speed, sub mode, brightness` |
| `0x0478 + 200·m` | 200 | macro m, 0-14 |

Button slots 0-7 are, in order: left, right, wheel click, forward, back, DPI +, DPI -, lighting button. The scroll wheel uses slots 22 and 23 (`8b` and `8c`), which the official app never changes.

## DPI

The app stores a DPI as a step: steps 1-50 are 100-5000 DPI by 100, steps 51-75 are 5200-10000 DPI by 200.
Each step maps to a sensor code from this table, indexed by step 0-50:

```
00 02 04 06 08 0b 0d 0f 12 14 16 19 1b 1d 20 22 24 27 29 2b 2e 30 32 34 37 39 3b 3e 40 42 45 47
49 4c 4e 50 53 55 57 5a 5c 5e 61 63 65 68 6a 6c 6f 71 73
```

Steps above 50 use the entry of step − 25 with the flag set to `1` (the sensor doubles it): 5200 DPI is the 2600 code `3b` with flag `1`.

The factory values have codes outside this table (for example `2d` and `8c`). Y codes `00 00` mean "same as X".

## Lighting

| Mode | Mode byte | Sub mode byte |
|---|---|---|
| Static | `01` | `02` |
| Breathing | `01` | `04` |
| Colorful breathing | `01` | `08` |
| Flashing | `01` | `10` |
| Wave | `02` | `00` |
| Alternating | `06` | `00` |
| Reactive | `07` | `00` |
| Off | `00` | `00` |

Speed is 1 (slow) to 8 (fast), stored as `9 - speed`. Brightness is stored as is; the factory value is 3.

The lighting button on the mouse changes the mode only until the mouse is unplugged; it does not change this memory.

## Button actions

| Bytes | Action |
|---|---|
| `81 00 00 00` / `82` / `83` | left / right / middle click |
| `85` / `84` | forward / back |
| `8a` / `89` / `88` | DPI + / DPI - / DPI cycle |
| `8b` / `8c` | scroll up / down |
| `8d` / `94` / `95` | profile cycle / profile + / profile - |
| `97` / `98` | polling rate + / - |
| `9b 04 00 00` | lighting mode switch |
| `8e 01 lo hi` | consumer key (media): `cd` play, `b7` stop, `b6` previous, `b5` next, `e9` volume up, `ea` volume down, `e2` mute, `0183` media player, `018a` mail; `ff 1f`-`ff 25` browser home, back, forward, stop, refresh, search, favorites |
| `8f mods key 00` | key combo; mods: 1 Ctrl, 2 Shift, 4 Alt, 8 Super; key is a USB HID usage |
| `90 00 key 00` | keyboard key |
| `91 slot lo hi` | macro slot 0-14, played `hi·256 + lo` times |
| `91 (slot+0x80) ff ff` | macro, repeated while the button is held |
| `91 (slot+0x40) ff ff` | macro, repeated until the button is pressed again |
| `99 key times interval` | fire: repeats a key (`81` = left click) `times` times, every `interval × 10` ms |
| `9a 01 code code` | sniper: uses the DPI code (plain table) while held |
| `00 00 00 00` | disabled |

## Macros

A macro is a list of 3-byte events, padded with zeros, at most 66 events:

| Bytes | Event |
|---|---|
| `84 key 00` / `04 key 00` | key press / release (USB HID usage) |
| `81 bit 00` / `01 bit 00` | mouse button press / release: `01` left, `02` right, `04` middle, `08` back, `10` forward |
| `06 lo hi` | wait `(hi·256 + lo) × 10` ms |
| `02 x y` | move the pointer (signed bytes) |

How a macro repeats is chosen by the button that plays it, not by the macro.

Note: mouse_m908 writes M711 macros at address `0x0000` instead of `0x0478 + 200·m`, which is why its macros never work on this mouse.

## Not mouse settings

The official app also has pointer speed, double-click speed and acceleration. Those are Windows settings (`HKEY_CURRENT_USER\Control Panel\Mouse`) and never reach the mouse.
