# Attention Interrupt System (AIS)

A personal desktop tool that forcibly interrupts hyperfocus at pre-scheduled
clock times: a fullscreen overlay appears on every monitor with a configured
message, stays up for a mandatory 8-second recovery window with no way to
dismiss or bypass it, then shows a dismiss button at a random position.

**Platforms:** Linux (Wayland: GNOME, and compositors with layer-shell such
as Sway, Hyprland, KDE or Umbriel) and Windows, one Rust project
with a shared core and a small platform abstraction for OS-specific window
control.

**Status:** early development, no release yet. Linux (layer-shell and
GNOME) and Windows are implemented, with tray icon, autostart and
installers for both. See
[`docs/SPEC.md`](docs/SPEC.md) for the full specification (requirements,
architecture, D-Bus/Win32 interfaces, and design decisions).

## Install

**Fedora:** install the RPM from the
[latest release](https://github.com/MawCeron/ais/releases/latest):

```sh
sudo dnf install ./ais-*.x86_64.rpm
```

It starts at your next login. To start it right away, or again after
*Quit*, open **AIS** from your app launcher.
To build the RPM yourself: `packaging/rpm/build.sh`.

**Windows 10/11:** run `ais-*-x86_64-setup.exe` from the
[latest release](https://github.com/MawCeron/ais/releases/latest). It
installs for your user (no admin rights), starts AIS at each logon and
restarts it if it crashes; uninstall it from Settings → Apps. To build
it yourself: `packaging/windows/build.sh` (needs `mingw32-nsis`).

**Other distros (x86_64, glibc 2.17 or newer):** run the install
script. It needs no root: it downloads the latest release, checks its
SHA-256, installs to `~/.local`, creates an empty config if you have
none, and enables and starts the systemd user unit.

```sh
curl -fsSL https://mawceron.dev/ais/install.sh | bash
```

Run it again to update; `... | bash -s -- --uninstall` removes AIS and
keeps your config. To build the tarball it installs:
`packaging/tarball/build.sh` (uses podman).

**From source:** install the binary to `~/.local/bin` and enable the
systemd user unit:

```sh
cargo install --path . --root ~/.local
install -Dm644 packaging/systemd/ais.service ~/.config/systemd/user/ais.service
systemctl --user daemon-reload
systemctl --user enable --now ais.service
```

For the app-launcher entry, also copy `packaging/ais.desktop` to
`~/.local/share/applications/` and `assets/icons/ais.svg` to
`~/.local/share/icons/hicolor/scalable/apps/`.

The unit needs a session that starts `graphical-session.target` (GNOME,
KDE, Umbriel, or wlroots compositors launched through uwsm). Otherwise,
run `ais` from your compositor's autostart. It restarts after a crash,
and logs go to `journalctl --user -u ais`.

**GNOME 50** also needs the companion Shell extension. The RPM installs
it; from source, copy it yourself:

```sh
cp -r gnome-extension ~/.local/share/gnome-shell/extensions/ais@mawceron.dev
```

Then log out and back in (Wayland can't reload the Shell) and run
`gnome-extensions enable ais@mawceron.dev`. Compositors with
layer-shell (Sway, Hyprland, KDE, Umbriel, ...) need nothing extra.

## Configure

Put your schedule in `~/.config/ais/config.toml`
(`%APPDATA%\ais\config.toml` on Windows):

```toml
[[interrupt]]
time = "12:30"
message = "Lunch time. Step away."
```

The tray menu's *Edit config* opens it, and *Reload config* applies
changes without a restart.

## License

[MIT](LICENSE)
