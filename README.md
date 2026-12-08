# Lucerna

A [redshift](https://github.com/jonls/redshift)-style blue light filter for the COSMIC desktop, with a tray icon and a colour temperature that follows sunrise and sunset or fixed hours.

It works on any Linux desktop, Wayland or X11, because it bypasses the compositor: it adjusts the colours directly on the monitor, via DDC/CI.

The interface is in Italian; menu labels are quoted below in Italian, followed by their English meaning.

- [Why DDC/CI](#why-ddcci)
- [Requirements](#requirements)
- [Permissions on /dev/i2c](#permissions-on-devi2c)
- [Installation](#installation)
- [Usage](#usage)
- [Configuration](#configuration)
- [How it works](#how-it-works)
- [Files created](#files-created)
- [Known limitations](#known-limitations)
- [Troubleshooting](#troubleshooting)
- [Building](#building)

## Why DDC/CI

Redshift, gammastep and wlsunset change the graphics card's gamma table. On Wayland they can only do so if the compositor offers the `wlr-gamma-control-unstable-v1` protocol, and cosmic-comp does not: the PR that added it was closed without being merged, and COSMIC's built-in Night Light is still an open request (November 2026). The compositor holds the graphics card exclusively, so not even a program with direct DRM access can change the gamma while the session is running.

DDC/CI is the channel through which the computer talks to the monitor over the cable (HDMI, DisplayPort, DVI). Among the standard (MCCS) commands are the gains of the three colour channels:

| VCP code | Meaning |
|---|---|
| `0x16` | red gain |
| `0x18` | green gain |
| `0x1A` | blue gain |

Lucerna lowers green and blue in proportion to the chosen temperature. It is the same effect as a gamma filter, achieved inside the monitor.

## Requirements

- Linux x86_64 with glibc 2.39 or newer (Fedora 41+, Ubuntu 24.04+, Debian 13+).
- An **external monitor** with DDC/CI. Built-in laptop screens do not support it.
- DDC/CI enabled in the monitor's menu (OSD); on many models it is on by default.
- Monitor in **User/Custom** colour mode. With factory presets (Standard, Cinema, Game, sRGB…) many monitors ignore RGB gains.
- A notification area that supports StatusNotifierItem for the icon: COSMIC, KDE Plasma, GNOME with the AppIndicator extension, Waybar, etc.
- `ddcutil`, for permissions and for checks.

Tested on Fedora with COSMIC (Wayland), AMD integrated graphics, one external monitor.

## Permissions on /dev/i2c

The monitor is reached through the `/dev/i2c-*` devices, which by default are accessible only to root. Without permissions Lucerna shows "nessun monitor DDC/CI" (no DDC/CI monitor) and `ddcutil` replies `Permission denied`.

**1. Install ddcutil.** It ships the udev rule `/usr/lib/udev/rules.d/60-ddcutil-i2c.rules`, which uses the `uaccess` tag to give the graphical session's user access to the graphics card's i2c buses.

```sh
sudo dnf install ddcutil        # Fedora
sudo apt install ddcutil        # Debian, Ubuntu
```

If `ls /dev/i2c-*` finds nothing, the kernel module is missing:

```sh
sudo modprobe i2c-dev
echo i2c-dev | sudo tee /etc/modules-load.d/i2c-dev.conf   # at every boot
```

**2. Apply the rule to the devices that already exist** (alternatively, reboot):

```sh
sudo udevadm control --reload
sudo udevadm trigger --subsystem-match=i2c-dev
```

**3. Check.** Your user name should appear in place of `$USER`, with `rw-`:

```sh
getfacl /dev/i2c-0 | grep $USER
ddcutil detect
ddcutil getvcp 16 18 1A         # three values should come back, one per channel
```

**If step 2 is not enough** (distributions without `uaccess`, remote sessions), use a dedicated group:

```sh
sudo groupadd --system i2c
sudo usermod -aG i2c $USER
echo 'KERNEL=="i2c-[0-9]*", GROUP="i2c", MODE="0660"' | sudo tee /etc/udev/rules.d/45-i2c.rules
sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=i2c-dev
```

Then log out and back in, because group membership takes effect from the next login. This rule grants access to all i2c buses, including those that do not lead to a monitor.

## Installation

Download `Lucerna-<version>-x86_64.AppImage` from the [releases](../../releases), then:

```sh
chmod +x Lucerna-*-x86_64.AppImage
./Lucerna-*-x86_64.AppImage &
```

To start it at every login, tick **Avvia all'accesso** (Start at login) in the icon's menu. This creates `~/.config/autostart/lucerna.desktop` with the path to the .AppImage file: if you move the file, untick and tick the option again.

AppImages require FUSE (`fusermount3`), already present on Fedora and on recent distributions.

The AppImage carries its update information (GitHub releases, `gh-releases-zsync`), so Gear Lever, AppImageUpdate and similar tools tell you when a newer release is out and download only what changed; the `.zsync` file beside it on the release is what they read.

## Usage

The icon is a disc in the colour of the current temperature: white during the day, orange at night, grey when Lucerna is off. Hovering over it shows the temperature in kelvin.

**Left click** switches between night and day. If the screen is currently warm (night, or more than halfway through a fade), the click selects **Spento** (Off); otherwise it selects **Sempre attivo** (Always on). Clicking again switches back. To return to automatic mode, choose **Alba e tramonto** or **Orari fissi** from the menu. On COSMIC and KDE Plasma the menu opens with the **right click**; other notification areas may open the menu on left click instead.

Menu items:

| Item | Effect |
|---|---|
| *3500 K · 1 monitor* | Information line: applied temperature and monitors reached via DDC/CI. |
| **Alba e tramonto** (Sunrise and sunset) | Night from sunset to sunrise, computed daily from latitude and longitude. |
| **Orari fissi (21:00–07:00)** (Fixed hours) | Night between `night_start` and `night_end` from the configuration. |
| **Sempre attivo** (Always on) | Fixed night temperature, at any hour. |
| **Spento** (Off) | The monitor's original gains. |
| **Temperatura notturna** (Night temperature) | 2700, 3000, 3500, 4000, 4500 or 5000 K. Other values can be set in the file. |
| **Modifica impostazioni…** (Edit settings…) | Opens the configuration file with the default editor (`xdg-open`). |
| **Avvia all'accesso** (Start at login) | Adds or removes autostart. |
| **Esci** (Quit) | Restores the original gains and exits. |

Choices made from the menu are saved immediately to the configuration file and take effect within a second.

## Configuration

File: `~/.config/lucerna/config.toml` (or `$XDG_CONFIG_HOME/lucerna/config.toml`). It is created on first launch with these values:

```toml
mode = "auto"
latitude = 40.85
longitude = 14.27
day_temp = 6500
night_temp = 3500
night_start = "21:00"
night_end = "07:00"
transition_min = 40
```

| Key | Values | Meaning |
|---|---|---|
| `mode` | `auto`, `fixed`, `on`, `off` | Sunrise and sunset, fixed hours, always on, off. |
| `latitude` | -90 to 90 | Decimal degrees, north positive. The default is Naples. |
| `longitude` | -180 to 180 | Decimal degrees, east positive. |
| `day_temp` | kelvin | Daytime temperature. At 6500 K the monitor stays as you set it. |
| `night_temp` | kelvin, from 1000 | Night temperature. Below 1900 K blue is switched off completely. |
| `night_start` | `"HH:MM"` | Start of night with `mode = "fixed"`. |
| `night_end` | `"HH:MM"` | End of night with `mode = "fixed"`. Can fall after midnight. |
| `transition_min` | minutes | Length of the fade, centred on the start and end of night. |

Missing keys take their default value. Lucerna rereads the file every minute, so manual edits do not require a restart. If the file contains an error, Lucerna carries on with the last valid configuration and writes the error to standard error.

When you save from the menu the file is rewritten from scratch and any comments are lost.

## How it works

Every 60 seconds, and right after a menu choice, Lucerna:

1. **Computes the night level**, from 0 (day) to 1 (full night). In `auto` mode sunrise and sunset for the local date come from the [`sunrise`](https://crates.io/crates/sunrise) crate; in `fixed` mode from the configured hours. The transition is a linear ramp `transition_min` long: with 40 minutes and sunset at 16:40, the fade runs from 16:20 to 17:00 and is exactly halfway at sunset.
2. **Derives the temperature**, interpolating linearly between `day_temp` and `night_temp`.
3. **Converts the temperature into three R, G, B factors** between 0 and 1, using Tanner Helland's black-body approximation, normalised so that 6500 K gives exactly (1, 1, 1). At 3500 K the factors are about 1.00 / 0.76 / 0.56.
4. **Writes the gains**: the monitor's original value × factor, rounded. It only writes channels whose value has changed, because the monitor stores gains in its internal memory and every write wears it a little. On a typical day this means a few dozen writes, concentrated in the fades.

### Original values and restore

At startup Lucerna reads each monitor's gains and saves them to `~/.local/state/lucerna/baseline.toml` **before** changing anything. On exit (Esci menu item, logout, `SIGTERM`, `SIGINT`, `SIGHUP`) it writes them back to the monitor and deletes the file.

If Lucerna is closed without being able to restore (`kill -9`, crash, power loss), the monitor stays warm and the file stays on disk. On the next launch Lucerna uses the values saved in the file, not the warmed ones it reads from the monitor, and restores them correctly on the next exit.

Monitors are identified by manufacturer, model and serial number read from the EDID.

## Files created

| Path | Contents |
|---|---|
| `~/.config/lucerna/config.toml` | Configuration. |
| `~/.local/state/lucerna/baseline.toml` | Original gains; exists only while Lucerna is running or after an unclean exit. |
| `~/.config/autostart/lucerna.desktop` | Only with **Avvia all'accesso** ticked. |

To uninstall: untick **Avvia all'accesso**, quit, delete the AppImage and the `~/.config/lucerna` folder.

## Known limitations

- External monitors with DDC/CI only. Built-in laptop screens do not change.
- Monitors are detected only at startup: a monitor connected later requires restarting Lucerna.
- If you change the RGB gains from the OSD while Lucerna is running, they are reset on exit to the values read at startup.
- Two identical monitors without a serial number in the EDID share the same entry in the original-values file.
- Beyond the polar circles, on days without sunrise or sunset, `auto` mode is not handled: use `fixed`.
- The **Avvia all'accesso** item does not handle paths containing `"`, `\`, `$` or `` ` ``.
- With monitors in standby or switched off, DDC writes fail and are retried every minute, with an error message each time.
- Colour rendering depends on the monitor: DDC gain has no standard scale and some models apply it rather non-linearly.

## Troubleshooting

**"nessun monitor DDC/CI" (no DDC/CI monitor) in the menu.** See [Permissions on /dev/i2c](#permissions-on-devi2c). If `ddcutil detect` shows the monitor but `ddcutil getvcp 16 18 1A` returns no values, the monitor does not expose its gains via DDC/CI.

**The menu counts the monitor but the colours do not change.** The monitor is on a factory preset: switch to User/Custom mode from the OSD.

**The icon does not appear.** The desktop's notification area does not support StatusNotifierItem. Lucerna keeps working anyway; to close it use `pkill -x lucerna`, which restores the colours.

**The monitor stayed warm after a crash.** Start Lucerna and close it from Esci: the original values are written back from the saved file.

**Diagnostic messages.** Run the AppImage from a terminal: Lucerna writes the monitors found, the original gains and every DDC error to standard error.

## Building

You need stable Rust, the libudev headers, squashfs-tools and zsync:

```sh
sudo dnf install systemd-devel squashfs-tools zsync    # Fedora
cargo test
./appimage.sh
```

`appimage.sh` builds in release mode, downloads the official AppImage runtime (type2-runtime) once into `target/`, writes the update information into the runtime, creates the squashfs image and produces `Lucerna-<version>-x86_64.AppImage` and `Lucerna-<version>-x86_64.AppImage.zsync` in the project folder. appimagetool is not needed.

**Releases are built by GitHub.** Publishing a release with a tag that matches the version in `Cargo.toml` (`v0.1.4` for `0.1.4`) starts `release.yml`, which builds the AppImage on Ubuntu 22.04 and attaches it with its `.zsync` file. `ci.yml` checks the formatting, runs clippy and the tests and builds the AppImage on every push; its AppImage is kept for a week.

### Layout

| Path | Contents |
|---|---|
| `src/main.rs` | The whole program: configuration, temperature calculation, DDC/CI, tray, tests. |
| `assets/` | AppImage icon and .desktop file. |
| `appimage.sh` | AppImage build. |
| `.github/workflows/` | `ci.yml` (checks and AppImage on every push) and `release.yml` (AppImage and .zsync on the release). |

Main dependencies: [`ddc-hi`](https://crates.io/crates/ddc-hi) for DDC/CI, [`ksni`](https://crates.io/crates/ksni) for the StatusNotifierItem icon, [`sunrise`](https://crates.io/crates/sunrise) for sunrise and sunset, [`chrono`](https://crates.io/crates/chrono), [`serde`](https://crates.io/crates/serde) and [`toml`](https://crates.io/crates/toml) for time and configuration, [`ctrlc`](https://crates.io/crates/ctrlc) for exit signals.

## License

[MIT](LICENSE)
