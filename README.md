# ScreenShift

A Windows tool that moves or swaps all windows between monitors at once.

- **Move**: send every window on monitor 1 to monitor 2
- **Swap**: exchange all windows between monitor 1 and monitor 2

Maximized and minimized windows stay that way, and neither the stacking order nor the active window changes.
Windows keep their position and size relative to the monitor. Windows that cannot be resized keep their size and only change position.

## Usage

### Tray app (`screenshift-tray.exe`)

Runs in the notification area.

**Hotkeys**: press a hotkey to show a number on each monitor, then type two of them.

| Action | Keys |
| --- | --- |
| Move all windows | `Ctrl+Alt+Shift+M` → source number → target number |
| Swap all windows | `Ctrl+Alt+Shift+S` → first number → second number |
| Cancel | `Esc`, or the same hotkey again (cancels by itself after 10 seconds) |

With only two monitors, numbers that leave no choice are skipped, so the swap hotkey runs immediately.

**Menu**: click the tray icon, pick a monitor, then choose where to move its windows or which monitor to swap with.

To start ScreenShift automatically, press `Win+R`, open `shell:startup`, and put a shortcut there.

### Command line (`screenshift.exe`)

```console
> screenshift list                  # list monitors and their windows
> screenshift move 1 2              # move all windows from monitor 1 to 2
> screenshift swap 1 2              # swap the windows of monitors 1 and 2
> screenshift move 1 2 --dry-run    # show what would move without moving it
```

## Configuration

Hotkeys can be changed in `%APPDATA%\ScreenShift\config.toml`.
Choose "Open settings file" from the tray menu to create and edit it, then "Reload settings" to apply the changes.

```toml
[hotkeys]
move = "Ctrl+Alt+Shift+M"
swap = "Ctrl+Alt+Shift+S"
```

## Windows that are not moved

- Windows on other virtual desktops
- Windows of apps running as administrator (unless ScreenShift runs as administrator too)
- The taskbar, the desktop, tooltips, and overlays

## Development

Geometry, input handling, and other logic are platform independent and can be tested on Linux too.

```sh
cargo test --lib                    # platform-independent logic
./scripts/test-windows.sh           # all tests on Windows, from WSL (requires cargo-xwin)
cargo xbuild --release              # build for Windows, from WSL
```

On Windows, `cargo build --release` and `cargo test` work as usual.

The integration tests in `tests/` only move windows they create themselves.
They need at least two monitors, and ScreenShift must not be running.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
