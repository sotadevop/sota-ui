# sotaUI

A modern, lightweight look for Windows 11, built from the ground up in Rust: taskbar, Start, search, window switcher,
quick settings, calendar, file previews and a file explorer.

**Status: test version (0.2).** Explorer stays in the background and its taskbar is only hidden, so the normal Windows
is always one click away. sotaUI does not replace anything permanently.

## What it does

- **Dark glass taskbar** that floats above the edge of the screen, with big colourful icons. It hides itself: move the
  mouse to the bottom edge to bring it back. Right-click the clock to keep it in view.
- **Your own bar:** one centred bar or two pieces side by side, and you choose what it shows: network, sound, battery,
  time, seconds, date, what is playing and more. Right-click the clock, then **Customize the bar...**.
- **App groups:** drag one icon onto another to make a group, drag more in, click it to open. Right-click a group to
  choose its icon: its apps in a small grid, a symbol with a background colour, or a picture.
- **Start and search:** the sota logo or the Windows key opens Start, Ctrl + Space the search bar. Both find apps,
  files and settings.
- **Window switcher** on Alt + Tab.
- **Live items:** what is playing (click to pause, right-click for the next song), a running timer, and a sign when an
  app uses the microphone or the camera.
- **Quick settings** that you put together yourself: click **Edit** to add, remove and drag things around. There are
  switches, sliders, what is playing, and the icons of background apps.
- **Calendar** with a timer and all your notifications. Click one to open its app.
- **File preview:** select a file and press Space. Plays videos and music, and shows pictures, text and the
  pages of a PDF. It follows the arrow keys, can fill the screen, and moves when you drag its top. Files that are only
  in the cloud are not downloaded for it.
- **File explorer** with tabs, search, a sidebar, and buttons to cut, copy, paste, rename and delete. It takes the place of the one from Windows: folders that other
  programs open appear in it too. The list of files is the one from Windows, so copying and dragging work as usual. Nothing in Windows is changed for this, and **Keys...** has a switch to get the old one back.
- **Right-click menu** in dark glass, in the file explorer and on the desktop. It has everything Windows and your
  programs offer there, with cut, copy, rename and delete as buttons at the top. Hold Shift while clicking the
  desktop to get the menu from Windows. A second copy of sotaUI stays in memory for it, so it opens at once.
- **Your own keys:** every key above can be switched off or changed. Right-click the clock, then **Keys...**.

## Install

Install it with SotaHub, which also updates it. While there are only test versions, choose **Newest beta** for sotaUI
there. SotaHub puts it in `%LOCALAPPDATA%\Programs\sotaUI`, and no administrator rights are needed. An update closes
sotaUI; if it does not come back by itself, open it again. It also runs from any other folder: it is one exe.

## The safety net

sotaUI only hides the Windows taskbar while it runs. If it closes, crashes or is killed, a second tiny copy of it
notices and brings the Windows taskbar back. If both are gone, run `sotaui.exe --restore`.

To close sotaUI: right-click the clock, then **Close sotaUI**. To remove it: switch off "Start with Windows" if you
switched it on, uninstall it in SotaHub or delete the exe, and delete the settings in `%LOCALAPPDATA%\sotaUI`.

## Not there yet

- Only on the main screen.
- Explorer cannot be switched off completely, because Store apps, the Settings app and notifications need it.
- Night light and Focus only open the page in Windows Settings: Windows has no official way to switch them.
- The preview plays what Windows itself can play. It has no trimming, and no preview of Word or Excel files.
- While a program that runs as administrator is in front, only Alt + Tab and the search work.
- Other programs draw their own right-click menus, and those stay as they are. On the desktop, files cannot be
  dragged with the right button while our menu is on.
- No red number badges on apps, and no support for screen readers yet.
- The exe is not signed, so Windows may warn before the first start.

## How it is built

| Part | What is in it |
|---|---|
| `crates/core` | Everything that does not need Windows: settings, layout, drag rules, search, glass, icon clean-up. Tested on any computer. |
| `crates/shell` | The app itself: windows, drawing (Direct2D), file explorer, previews, media, sound. |

It draws with the processor into small bitmaps instead of keeping a graphics card connection open, because the bar is
small and that connection often costs more memory than the whole app. When nothing changes, nothing is drawn.

Build it with Rust on Windows:

```sh
cargo test
cargo build --release
```

The result is `target/release/sotaui.exe`, one file without an installer. Settings are in
`%LOCALAPPDATA%\sotaUI\settings.json`.
