# sotaUI

A modern, lightweight shell for Windows 11, built from the ground up in Rust. It starts with the taskbar and grows into
a full replacement for the parts of Windows that Explorer draws today.

**Status: early test version (0.1).** The taskbar works next to Explorer, which stays in the background, so the normal
taskbar is always one click away. sotaUI does not replace anything permanently.

## What it does

- **Dark glass taskbar** that floats above the edge of the screen, with big colourful icons.
- **Two layouts:** one centred bar, or two pieces side by side. Right-click an empty spot or the clock to switch.
- **App groups:** drag one icon onto another to make a group, drag more in, click it to open. Right-click a group to
  choose its icon: its apps, a symbol with a colour, or a picture.
- **Now playing:** title, artist and cover of what is playing in Spotify, a browser and so on. Click to pause,
  right-click for the next song.
- **Windows and pinned apps:** click to open, switch or minimize, middle-click for a new window. Your Windows taskbar
  pins are copied over on the first start (Store apps have to be added by hand: open them, right-click, "Keep in
  taskbar").
- **Files too:** drag a program, shortcut or file from the desktop onto the bar to pin it.
- **Clock, network, sound and battery.** The mouse wheel over the sound symbol changes the volume.

## Install

Install it with SotaHub, which also updates it. While there are only test versions, choose **Newest beta** for sotaUI
there. SotaHub puts it in `%LOCALAPPDATA%\Programs\sotaUI`, and no administrator rights are needed. An update closes
sotaUI, so open it again afterwards. It also runs from any other folder: it is one exe.

## The safety net

sotaUI only hides the Windows taskbar while it runs. If it closes, crashes or is killed, a second tiny copy of it
notices and brings the Windows taskbar back. If both are gone, run `sotaui.exe --restore`.

To close sotaUI: right-click the clock, then **Close sotaUI**. To remove it: switch off "Start with Windows" if you
switched it on, uninstall it in SotaHub or delete the exe, and delete the settings in `%LOCALAPPDATA%\sotaUI`.

## Not there yet

- Only on the main screen.
- The Start button, search, quick settings and calendar open the ones from Windows.
- Icons of background apps (the "hidden icons" arrow) are only on the Windows taskbar. Right-click the clock, then
  **Show the Windows taskbar** to reach them.
- No red number badges on apps.
- No support for screen readers yet.
- The exe is not signed, so Windows may warn before the first start.

## How it is built

| Part | What is in it |
|---|---|
| `crates/core` | Everything that does not need Windows: settings, layout, drag rules, glass, icon clean-up. Tested on any computer. |
| `crates/shell` | The app itself: windows, drawing (Direct2D), Explorer, media, sound. |

It draws with the processor into small bitmaps instead of keeping a graphics card connection open, because the bar is
small and that connection often costs more memory than the whole app. When nothing changes, nothing is drawn.

Build it with Rust on Windows:

```sh
cargo test
cargo build --release
```

The result is `target/release/sotaui.exe`, one file without an installer. Settings are in
`%LOCALAPPDATA%\sotaUI\settings.json`.
