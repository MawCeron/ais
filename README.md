# Attention Interrupt System (AIS)

A personal desktop tool that forcibly interrupts hyperfocus at pre-scheduled
clock times: a fullscreen overlay appears on every monitor with a configured
message, stays up for a mandatory 8-second recovery window with no way to
dismiss or bypass it, then shows a dismiss button at a random position.

**Platforms:** Linux (Fedora, GNOME, Wayland) and Windows, one Rust project
with a shared core and a small platform abstraction for OS-specific window
control.

**Status:** early development: config, scheduler, daemon/overlay modes and
the overlay UI work; platform backends are still a no-op stub. See
[`docs/SPEC.md`](docs/SPEC.md) for the full specification (requirements,
architecture, D-Bus/Win32 interfaces, and design decisions).

## License

[MIT](LICENSE)
