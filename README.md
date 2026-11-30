# cobra-deck

A keyboard-driven terminal app to configure the **Redragon M711 Cobra** gaming mouse on Linux.
It does everything the official Windows software does for this mouse (DPI levels, lighting, buttons, macros, polling rate, profiles), and it talks to the mouse directly, so nothing has to run in the background.

```
╭ cobra-deck · Redragon M711 Cobra ───────────────────────────────────────────── ● /dev/hidraw6 ╮
│Profile   1 ★   2   3   4   5     [ ] switch profile · ★ in use on the mouse                    │
╰────────────────────────────────────────────────────────────────────────────────────────────────╯
 1 DPI    2 Lighting    3 Buttons    4 Macros    5 Performance
╭ DPI levels · profile 1 ──────────────────────────────────╮╭ How it works ──────────────────────╮
│                                                          ││                                    │
│   Level 1  ━──────────────────     500 DPI        ● on   ││ The DPI buttons behind the wheel   │
│                                                          ││ move between the levels that are   │
│   Level 2  ━━─────────────────    1000 DPI        ● on   ││ on.                                │
│                                                          ││                                    │
│   Level 3  ━━━━━──────────────    1600 DPI        ● on   ││ ◀ in use is the level the mouse    │
│                                                          ││ starts on; press c to change it.   │
│ › Level 4  ━━━━━━━━──────   3000 DPI      ● on  ◀ in use ││                                    │
│                                                          ││ 100-5000 DPI in steps of 100,      │
│   Level 5  ━━━━━━━━━━━━━━─────    6000 DPI        ○ off  ││ 5200-10000 in steps of 200.        │
╰──────────────────────────────────────────────────────────╯╰────────────────────────────────────╯
 ● 1 change(s) not on the mouse yet   a apply  u undo
 ↑↓ level   ←→ change   ⇧←→ ±10 steps   enter type   space on/off   c current   x split X/Y   ? help
```

Only this mouse is supported (USB id `04d9:fc30`). Other Redragon mice use other memory layouts.

## What it can do

- **DPI**: 5 levels per profile, 100-10000 DPI, each one on or off, with separate X and Y values if you want them, and the level the mouse starts on.
- **Lighting**: static, breathing, colorful breathing, flashing, wave, alternating, reactive or off, with color (presets or exact RGB), speed and brightness.
- **Buttons**: any of the 8 buttons can be a click, DPI or profile control, polling rate control, lighting switch, media key, browser key, shortcut, any keyboard key, a key combo with Ctrl/Shift/Alt/Super, a macro, a "fire" button that repeats a click or key, a sniper button that lowers the DPI while held, or nothing.
- **Macros**: 15 macros of up to 66 steps, recorded from the keys you type (with real timing) or built step by step from key taps, mouse clicks and waits. A button can play a macro once, N times, while held, or until pressed again.
- **Performance**: polling rate (125-1000 Hz) and scroll speed per profile.
- **Profiles**: 5 profiles, each with all of the above; pick the one in use or copy one into another.

Changes stay a draft until you apply them with `a`. The app then reads the mouse again and tells you if anything did not stick. Before the first change of the day it saves the whole mouse memory to `~/.local/state/cobra-deck`, so `cobra-deck restore FILE` can always bring the old settings back.

Settings are stored in the mouse, so they also work on other computers and without this app running.

## Keys

| Key | Action |
|---|---|
| `1`-`5`, `Tab` / `Shift+Tab` | switch section |
| `[` `]` | previous / next profile |
| `↑` `↓` `←` `→` (or `h` `j` `k` `l`) | move / change the value |
| `Shift` + `←` `→` | bigger DPI steps, finer color steps |
| `Enter` | type a value or open a choice |
| `a` | apply the changes to the mouse |
| `u` | undo every change that is not applied |
| `F5` | read the settings from the mouse again |
| `?` | help |
| `q` / `Esc` | quit (asks first if something is not applied) |

Macros: `r` records, `n` adds a step, `d` deletes, `Shift+J` / `Shift+K` moves, `R` renames, `C` clears.

## Command line

```
cobra-deck                         open the app
cobra-deck show                    print the settings stored on the mouse
cobra-deck dpi 2 1600              set DPI level 2 of the active profile
cobra-deck dpi 2 1600 3            the same, for profile 3
cobra-deck profile 3               switch the mouse to profile 3
cobra-deck light static ff8800     set the lighting of the active profile
cobra-deck backup [FILE]           save the mouse memory
cobra-deck restore FILE            write a backup back to the mouse
```

The commands are handy in window manager keybinds, for example a key that switches to a low-DPI profile for drawing.

## Install

It needs Linux with `hidraw` (any normal kernel). There are no runtime dependencies.

```sh
cargo build --release
install -m 755 target/release/cobra-deck ~/.local/bin/
```

The mouse settings are only writable by root unless a udev rule gives the logged-in user access:

```sh
sudo install -D -m 644 contrib/70-cobra-deck.rules /etc/udev/rules.d/70-cobra-deck.rules
sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw
```

The rule only matches this mouse and uses the `uaccess` tag (systemd-logind or elogind).

### Colors

The app uses the terminal palette. To use other colors, write `~/.config/cobra-deck/theme.toml`; it is read again whenever it changes, so a theme switcher can recolor the app while it is open:

```toml
primary = "#bd93f9"
on_primary = "#282a36"
text = "#f8f8f2"
muted = "#c0c0c0"
border = "#6272a4"
dim = "#4d4f66"
accent = "#ff79c6"
error = "#ff5555"
popup = "#303241"
```

## How it works

The mouse keeps its settings in a small memory that is read and written with HID feature reports. cobra-deck uses the Linux `hidraw` interface for that, so the kernel driver stays attached and the mouse keeps working while you change it.

The memory layout comes from reverse engineering the official Windows configurator. It is documented in [docs/protocol.md](docs/protocol.md).

## Known quirks

- The right side of the light strip always leans to red. The official software shows the same, so it is the hardware.
- Pressing the lighting button on the mouse changes the mode only until the mouse is unplugged.
- Factory DPI values that are not on the official 100/200 steps show with `≈` until you change them.
- Pointer speed, acceleration and double-click speed are system settings, not mouse settings. On sway they go in the `input` section of the config.
