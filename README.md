# Attention Interrupt System (AIS)

A personal desktop tool that forcibly interrupts hyperfocus at pre-scheduled
clock times: a fullscreen overlay appears on every monitor with a configured
message, stays up for a mandatory 8-second recovery window with no way to
dismiss or bypass it, then shows a dismiss button at a random position.

**Platforms:** Linux (Wayland: GNOME, and compositors with layer-shell such
as Sway, Hyprland, KDE or Umbriel) and Windows, one Rust project
with a shared core and a small platform abstraction for OS-specific window
control.

**Status:** early development: config, scheduler, daemon/overlay modes and
the iced overlay UI and both Linux backends (layer-shell and GNOME) are
implemented; Windows is still a no-op stub. See
[`docs/SPEC.md`](docs/SPEC.md) for the full specification (requirements,
architecture, D-Bus/Win32 interfaces, and design decisions).

## Linux setup

On compositors with layer-shell (Sway, Hyprland, KDE, Umbriel, ...) there's
nothing extra to install. GNOME 50 needs the companion Shell extension:

```sh
cp -r gnome-extension ~/.local/share/gnome-shell/extensions/ais@mawceron.github.io
# log out and back in (Wayland can't reload the Shell), then:
gnome-extensions enable ais@mawceron.github.io
```

Then put your schedule in `~/.config/ais/config.toml`:

```toml
[[interrupt]]
time = "12:30"
message = "Lunch time. Step away."
```

To start it at login and have it restart after a crash, install it with
cargo and enable the systemd user unit:

```sh
cargo install --path .
install -Dm644 packaging/systemd/ais.service ~/.config/systemd/user/ais.service
systemctl --user daemon-reload
systemctl --user enable --now ais.service
```

This needs a session that starts `graphical-session.target` (GNOME, KDE,
Umbriel, or wlroots compositors launched through uwsm). Otherwise, run
`ais` from your compositor's autostart. Logs go to
`journalctl --user -u ais`.

## License

[MIT](LICENSE)
