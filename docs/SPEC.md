# Attention Interrupt System — Software Specification

| | |
|---|---|
| **Document status** | Draft, partially implemented (Windows backend pending) |
| **Component scope** | Single cross-platform project: Linux (Wayland: GNOME 50, and layer-shell compositors such as Sway, Hyprland, KDE, Umbriel) + Windows |
| **Author** | Mauricio Cerón |
| **Version** | 0.6 |

---

## 1. Purpose and scope

### 1.1 Purpose
Define the functional and non-functional requirements, architecture, and
key design decisions for a personal, open-source desktop application that
forcibly interrupts hyperfocus states at pre-scheduled clock times, holds a
mandatory recovery window, and returns control to the user.

### 1.2 Scope
In scope: single-user, single-machine desktop application targeting both
Linux (Wayland) and Windows, built as **one Rust project** with a shared
core and a platform abstraction layer for the OS-specific window-control
operations. On Linux, compositors with `wlr-layer-shell` need nothing
else; GNOME, which lacks it, needs the GNOME Shell extension companion
included here (ADR-009).

Out of scope (this document): telemetry/analytics, networked/multi-device
functionality, macOS support, any accessibility accommodation beyond what's
noted as a risk in §8.

### 1.3 Definitions

| Term | Meaning |
|---|---|
| Interrupt | A single scheduled event that triggers the overlay |
| Overlay | The fullscreen blocking window shown during an interrupt |
| Recovery window | The 8-second forced wait between overlay appearing and the dismiss control becoming available |
| Dismiss control | The button that ends the interrupt when clicked |
| Platform backend | The `cfg(target_os)`-selected module implementing window pinning/placement for one OS |
| Extension | The GNOME Shell extension companion process (Linux backend only) |
| Session bus | The D-Bus session (per-user) bus used for Linux app-extension IPC |

---

## 2. Functional requirements

Platform-neutral unless marked otherwise.

| ID | Requirement | Priority |
|---|---|---|
| FR-1 | The system SHALL read a user-editable config file defining zero or more scheduled interrupts, each with a `time` (24h HH:MM) and a `message` (free text). | Must |
| FR-2 | The system SHALL trigger an interrupt when local system time matches a configured `time`, at most once per configured entry per calendar day. | Must |
| FR-3 | On trigger, the system SHALL display a fullscreen overlay on every connected monitor simultaneously. | Must |
| FR-4 | Each overlay SHALL display the configured `message` text. | Must |
| FR-5 | The system SHALL NOT display any dismiss control for the first 8 seconds after an interrupt triggers. | Must |
| FR-6 | After 8 seconds, the system SHALL display exactly one dismiss control (button), positioned at a random screen location, regenerated on each interrupt occurrence. | Must |
| FR-7 | Activating the dismiss control SHALL close all overlay windows across all monitors and return the desktop to its prior usable state. | Must |
| FR-8 | The system SHALL provide no alternate means of dismissing the overlay before the 8-second window elapses (no Esc key, no click-through, no window-manager close action honored). | Must |
| FR-9 | The system SHALL start automatically at user login without manual action, on both supported platforms. | Must |
| FR-10 | The system SHALL NOT persist, log, or expose any record of interrupt occurrences, dismissal times, or hyperfocus duration. | Must |
| FR-11 | The system SHALL NOT implement escalation levels, snooze, or skip functionality. | Must (explicit exclusion) |
| FR-12 | The system SHALL fail to start (with a clear error) if the config file is missing or malformed, rather than starting with silent defaults. | Should |
| FR-13 | On Linux, the overlay SHALL use `wlr-layer-shell` surfaces on the Overlay layer when the compositor offers them; otherwise (GNOME) window pinning/placement SHALL be delegated to the GNOME Shell extension over D-Bus. | Must (Linux) |
| FR-14 | On Windows, window pinning/placement SHALL be performed in-process via native Win32 APIs, with no companion process required. | Must (Windows) |
| FR-15 | The core application logic (config parsing, scheduling, overlay state machine, UI rendering) SHALL be identical across both platforms, isolated from platform-specific code via a single abstraction boundary. | Must |

## 3. Non-functional requirements

| ID | Requirement | Priority |
|---|---|---|
| NFR-1 (Performance) | Idle CPU/memory footprint SHALL be negligible (background scheduler polling only; no continuous rendering while idle). | Must |
| NFR-2 (Footprint) | Compiled binary SHALL avoid heavyweight GUI runtimes (no Electron/Qt/browser engine); target is a native, compiled, single-digit-MB executable on each platform. | Must |
| NFR-3 (Reliability) | If the process crashes or is killed, the platform's service/startup manager SHALL restart or relaunch it automatically. | Should |
| NFR-4 (Reliability) | A crash during an active overlay SHOULD NOT leave the desktop in a permanently blocked state (see Risk R-1, §8). | Must |
| NFR-5 (Security/Privacy) | No network access is required or permitted by the core application. All IPC (Linux) is local (session D-Bus only). | Must |
| NFR-6 (Security) | The D-Bus interface (Linux) SHALL only be reachable on the user's own session bus, not system-wide. | Must |
| NFR-7 (Portability) | All OS-specific code SHALL live behind a single `platform` module boundary, so the shared core never contains `cfg(target_os)` branching directly. | Must |
| NFR-8 (Maintainability) | The D-Bus interface between app and GNOME extension SHALL be versioned/documented so either side can evolve independently. | Should |
| NFR-9 (Usability) | Message text SHALL be user-configurable without recompilation, identically on both platforms. | Must |
| NFR-10 (Compatibility) | Linux target is Fedora 44 (ships GNOME 50) / Wayland session — GNOME 50 ships with no X11 compatibility code, so Wayland is effectively the only supported session on this target. No support commitment for GNOME versions where the Shell extension API differs materially from GNOME 50. Other Linux targets: any Wayland compositor implementing `zwlr_layer_shell_v1` (verified on Umbriel). Windows target is current-stable Windows 10/11. | Should |
| NFR-11 (Consistency) | Overlay timing (8s wait), button behavior, and message rendering SHALL look and behave identically across platforms, so the user's experience doesn't differ by OS. | Must |

## 4. Architecture overview

Single Cargo project, one binary per platform, shared core. The binary
runs in one of two modes (ADR-008): a long-lived **daemon** that owns the
config and the clock, and a short-lived **overlay** process that the daemon
spawns per interrupt and that exits on dismiss.

### 4.1 Project layout

```
ais/                     (single Rust project)
  src/
    main.rs              (mode dispatch: daemon | overlay)
    daemon.rs            (daemon mode - poll loop, spawns/supervises overlay)
    config.rs            (shared - config file loading/validation)
    scheduler.rs          (shared - clock-time trigger logic)
    overlay/
      mod.rs            (shared - iced state, messages, view)
      windowed.rs       (shared - runner: fullscreen windows + Pinner)
    platform/
      mod.rs            (run_overlay / recovery_pinner, Pinner trait)
      linux/mod.rs      (backend selection, D-Bus Pinner for GNOME)
      linux/layer_shell.rs (runner: layer-shell surfaces, no Pinner)
      windows.rs        (Windows backend: direct Win32 calls)
  gnome-extension/         (Linux-only companion; separate packaging, not part of the Cargo build)
```

### 4.2 Platform abstraction

The core calls two functions in `platform`: `run_overlay(message)` and
`recovery_pinner()`. Behind them, each platform picks how the overlay's
surfaces are made (ADR-009):

| Session | Surfaces | Pinner |
|---|---|---|
| Linux, compositor offers `zwlr_layer_shell_v1` | One layer surface per output, Overlay layer; compositor shortcuts inhibited (§4.2) | None needed |
| Linux, GNOME (no layer-shell) | Fullscreen windows (`overlay::windowed`) | D-Bus to GNOME extension |
| Windows | Fullscreen windows (`overlay::windowed`) | Win32 |

Where windows are used, they're forced above everything by a `Pinner`:

```rust
trait Pinner {
    /// Force the given window (by native handle/pid) to fullscreen,
    /// above all other windows, on the given monitor.
    fn pin(&self, window_ref: WindowRef, monitor_index: usize) -> Result<()>;

    /// Reverse `pin`.
    fn unpin(&self, window_ref: WindowRef) -> Result<()>;

    /// Enumerate connected monitors and their geometry.
    fn list_monitors(&self) -> Result<Vec<MonitorInfo>>;
}
```

- **Linux layer-shell (`platform::linux::layer_shell`):** no `Pinner`.
  The compositor itself keeps Overlay-layer surfaces above everything,
  on every workspace. Chosen at runtime when the compositor advertises
  `zwlr_layer_shell_v1`.
- **Compositor shortcuts (FR-8):** layer-shell alone leaves the
  compositor's own bindings (Alt+Tab, workspace switching) active.
  `platform::linux::keyboard_guard` maps a transparent 1x1 Overlay-layer
  surface that takes the keyboard exclusively and requests
  `keyboard-shortcuts-inhibit` for it (iced_layershell doesn't expose its
  own surfaces). If the compositor lacks the protocol, the overlay
  surfaces take the keyboard instead and shortcuts stay active.
- **Linux GNOME (`platform::linux::DbusPinner`):** implements `Pinner` by
  making D-Bus calls to the GNOME Shell extension (see §5.1). Required
  because Mutter offers neither layer-shell nor any other way for a
  client to self-position or force-above-everything (see ADR-003).
- **Windows backend (`platform::windows`):** implements `Pinner` directly,
  in-process, via Win32 (`SetWindowPos` with `HWND_TOPMOST`,
  `EnumDisplayMonitors` for monitor geometry). No companion process needed
  — Win32 grants this capability to any application directly (see
  ADR-007).

### 4.3 Component diagram

```mermaid
flowchart TB
    subgraph Core["ais (Rust) - shared core"]
        A[config.rs]
        B[scheduler.rs]
        C[overlay - iced UI + state]
    end

    Core -->|run_overlay| Sel{{platform}}

    Sel -->|layer-shell compositor| LS[platform::linux::layer_shell<br/>Overlay-layer surfaces]
    Sel -->|GNOME| Linux[overlay::windowed + DbusPinner]
    Sel -->|Windows| Windows[overlay::windowed + Win32 Pinner]

    Linux -->|D-Bus, session bus| Ext[GNOME Shell Extension - GJS<br/>org.attentioninterrupt.Shell]
    Windows -->|in-process calls| Win32[Win32 API<br/>SetWindowPos / EnumDisplayMonitors]
```

### 4.4 Trigger-to-dismiss sequence

```mermaid
sequenceDiagram
    participant S as Scheduler
    participant O as Overlay (iced)
    participant P as Pinner (platform backend)
    participant U as User

    S->>O: trigger(message) [time == configured HH:MM]
    O->>P: list_monitors()
    P-->>O: monitor geometry
    O->>O: show fullscreen overlay, start 8s timer
    O->>P: pin(window_ref, monitor_index) per monitor, retried each frame until the window is found
    Note over O: dismiss control hidden
    O->>O: 8s elapsed
    O->>O: render dismiss control at random position
    U->>O: click dismiss control
    O->>P: unpin(window_ref) per monitor
    O->>O: close all overlay windows
```

In the two-process model (§4.5), "Scheduler" above is the daemon process and
"trigger" is the daemon spawning `ais overlay <message>`.

### 4.5 Process model

| Mode | Invocation | Lifetime | Responsibilities |
|---|---|---|---|
| Daemon | `ais` or `ais daemon` | Started at login, runs until logout or Quit | Load/validate config (FR-1, FR-12), poll the clock, spawn one overlay per trigger, supervise it (R-1), show the tray icon (ADR-010) |
| Overlay | `ais overlay <message>` | One interrupt | Pin, show overlay on every monitor, enforce the 8s recovery window, exit on dismiss. Never reads the config. |

- At most one overlay process exists at a time. Triggers that fire while an
  overlay is active are queued in the daemon and shown in order after the
  current one exits.
- While no interrupt is active, no GUI process and no window exist (NFR-1).

## 5. Interface specifications

### 5.1 Linux: D-Bus contract (app to GNOME Shell extension)

**Bus:** session
**Service name:** `org.attentioninterrupt.Shell`
**Object path:** `/org/attentioninterrupt/Shell`

| Method | Signature | Description |
|---|---|---|
| `Pin` | `(pid: u32, monitor_index: i32) -> ()` | Find the window owned by `pid` whose title is `ais-overlay-<monitor_index>`; move it to that monitor, make it fullscreen, above all others and visible on every workspace, and focus it. Returns `org.attentioninterrupt.Shell.Error.NotFound` if the window doesn't exist yet (the caller retries) and `org.freedesktop.DBus.Error.InvalidArgs` for a bad monitor index. Idempotent. |
| `Unpin` | `(pid: u32) -> ()` | Reverse `Pin` for every pinned window of `pid`. No-op if none. |
| `ListMonitors` | `() -> a(iuuii)` | Returns `(index, width, height, x, y)` for each connected monitor. |

Interface name: `org.attentioninterrupt.Shell`. Implementation:
`gnome-extension/extension.js`; client: `src/platform/linux.rs`.

- **Window identity:** all overlay windows share one pid, so the title
  tells them apart. Only windows with that title are ever pinned, so a
  session-bus caller can't pin arbitrary windows.
- **Pin lifetime:** a pin is tied to its window. When the window is
  unmanaged (dismissed, or the overlay process died) the extension drops
  the pin itself, without needing `Unpin`.
- **Overview block (FR-8):** while any window is pinned, the extension
  hides the Activities Overview as soon as it starts showing.

### 5.2 Windows: native API surface (in-process, no IPC)

| Win32 call | Purpose |
|---|---|
| `EnumDisplayMonitors` | Enumerate connected monitors and geometry (equivalent to Linux's `ListMonitors`) |
| `EnumWindows` + `GetWindowThreadProcessId` + `GetWindowTextW` | Find the overlay's own `ais-overlay-<i>` windows, as the GNOME extension does |
| `SetWindowPos(hwnd, HWND_TOPMOST, ...)` | Move the window onto its monitor and above all others (equivalent to `Pin`) |
| `SetWindowPos(hwnd, HWND_NOTOPMOST, ...)` | Release always-on-top (equivalent to `Unpin`) |
| `SetWindowsHookExW(WH_KEYBOARD_LL, ...)` | FR-8: swallow every keystroke while the overlay runs (Alt+Tab, Windows key, Alt+F4). Ctrl+Alt+Del can't be hooked. |
| `Shell_NotifyIconW` + `TrackPopupMenu` | Tray icon and its menu (ADR-010) |

Borderless fullscreen comes from iced's window settings. The binary uses
the Windows GUI subsystem, so no console window appears at login or
behind the overlay, where closing it would kill the overlay. Errors
that end the process (a bad config, FR-12) show in a `MessageBoxW`
dialog instead, since stderr goes nowhere. No
service/extension/IPC layer is required on this backend: everything
above is called directly by the core app.

### 5.3 Daemon to overlay contract (same binary, no IPC)

| Aspect | Contract |
|---|---|
| Launch | Daemon runs `std::env::current_exe()` with args `overlay <message>` |
| Success | Exit code `0`: the user dismissed the overlay |
| Failure | Any non-zero exit code or termination by signal |
| On failure | Daemon calls `Pinner::unpin(WindowRef(child_pid))` and logs to stderr. It does **not** relaunch the overlay, so a crashing overlay cannot turn into a permanent block. |

## 6. Configuration specification

**Path:**
- Linux: `$XDG_CONFIG_HOME/ais/config.toml`, falling back
  to `~/.config/ais/config.toml`
- Windows: `%APPDATA%\ais\config.toml`

**Schema (identical on both platforms):**

```toml
[[interrupt]]
time = "12:30"       # required, 24h HH:MM, local time
message = "Lunch time. Step away."   # required, free text
```

| Field | Type | Required | Constraint |
|---|---|---|---|
| `time` | string | yes | Must parse as 24h `HH:MM` |
| `message` | string | yes | Non-empty |

Fields deliberately not configurable in this version: recovery window
duration (fixed 8s), button size, overlay color.

## 7. Architecture Decision Records

### ADR-001: Implementation language — Rust
- **Status:** Accepted
- **Context:** Need a light, compiled, cross-platform-capable language for
  a personal open-source tool that others may build from source.
- **Decision:** Use Rust.
- **Consequences:** No GC pauses; memory safety without manual management;
  Cargo simplifies dependency/build and cross-platform target story.

### ADR-002: GUI toolkit — egui/eframe
- **Status:** Superseded by ADR-009
- **Context:** Needed real widgets (a clickable button) without pulling in
  a heavyweight framework (Qt) or a webview-based one (Electron/Tauri
  explicitly rejected — "no web embedded").
- **Decision:** Use `egui` via the `eframe` native backend, on both
  platforms.
- **Consequences:** Small compiled footprint, native rendering, same UI
  code runs on Linux and Windows. Known constraint: cannot combine
  `fullscreen + transparent + always_on_top` on one viewport (upstream
  crash bug, egui issue #4091, unresolved as of last check) — design uses
  a solid background to avoid this combination entirely. A second,
  independent upstream bug (egui issue #4458) causes rendering to break
  when `with_always_on_top` is combined with a window sized exactly to the
  screen — which describes every overlay window in this project by
  definition. Because of this, **egui's own `with_always_on_top()`
  ViewportBuilder flag SHALL NOT be used anywhere in this project.**
  Overlay windows request fullscreen from egui only; "always above
  everything" is handled exclusively by the platform `Pinner` backend
  (D-Bus extension on Linux, `SetWindowPos`/`HWND_TOPMOST` on Windows —
  see §4.2), which was already the plan for other reasons (ADR-003) and
  now also sidesteps both known egui bugs by construction.

### ADR-003: Always-on-top / multi-monitor strategy on GNOME Wayland
- **Status:** Accepted
- **Context:** Wayland's security model prevents client apps from
  self-positioning windows or forcing themselves above other windows.
  GNOME/Mutter does not implement `wlr-layer-shell`. Without a workaround,
  the overlay could be trivially bypassed via Alt+Tab/Overview, conflicting
  with FR-8.
- **Options considered:** (1) fullscreen-only, accept bypass risk; (2)
  companion GNOME Shell extension using privileged Meta/Shell APIs over
  D-Bus; (3) run under X11 instead.
- **Decision:** Option 2.
- **Rationale:** Option 1 defeats the core purpose via muscle-memory
  escape. Option 3 was rejected as abandoning the target environment
  rather than solving the design problem.
- **Consequences:** Linux backend requires a second, separately-packaged
  component with its own GNOME-version compatibility surface (NFR-10,
  Risk R-2). Note also that GNOME 50 (shipped in Fedora 44, the target
  release) removes X11 compatibility code entirely, further closing off
  Option 3 as a viable fallback going forward — this target is Wayland-only
  in practice.

### ADR-004: Interrupt severity model — single hard level, no escalation
- **Status:** Accepted
- **Decision:** One interrupt level only: immediate full block, no
  soft/medium stages.
- **Rationale:** A dismissible first stage would be cleared via muscle
  memory without breaking hyperfocus — the failure mode this project
  exists to fix.

### ADR-005: Scheduling model — fixed clock times only
- **Status:** Accepted
- **Decision:** Trigger only on fixed configured clock times; no
  idle/activity-based adaptive scheduling.
- **Rationale:** The actual problem is missing fixed events (lunch,
  checkout time), not general unbounded hyperfocus duration.

### ADR-006: No logging or usage tracking
- **Status:** Accepted
- **Decision:** No persistence of any interrupt/dismissal event data.
- **Rationale:** Explicit owner requirement; avoids an unnecessary privacy
  surface.

### ADR-007: Single unified project instead of separate Linux/Windows codebases
- **Status:** Accepted (supersedes earlier working assumption of building
  the Linux version as a standalone project first)
- **Context:** Initial planning treated Linux and Windows as separate
  builds to be designed and implemented independently, given how different
  their window-control mechanisms are (privileged D-Bus/extension calls vs.
  direct Win32 calls).
- **Decision:** Build one Rust project with a shared core (config,
  scheduler, overlay state machine, UI) and a `Pinner` trait with one
  implementation per OS (`platform::linux`, `platform::windows`).
- **Rationale:** The platform difference is confined to *how* a window
  gets forced above everything and placed on a monitor — every other
  behavior (FR-1 through FR-12) is identical and would otherwise be
  duplicated and prone to drifting out of sync between two codebases.
- **Consequences:** Requires defining the `Pinner` trait boundary (§4.2)
  before either backend is implemented. The Linux backend remains the
  heavier of the two (external extension + D-Bus + packaging), while the
  Windows backend is comparatively simple (in-process Win32 calls, no
  companion component) — this asymmetry is expected, not a design flaw.

### ADR-008: Two modes in one binary (daemon + overlay process)
- **Status:** Accepted
- **Context:** A single process that both schedules and renders keeps a GUI
  runtime resident all day and, if it crashes mid-interrupt, leaves no one
  to release the pin (R-1). A Go daemon + Rust UI split was considered.
- **Decision:** One Rust binary with two modes. The daemon spawns the
  same executable in overlay mode per interrupt and supervises it.
- **Rationale:** The process split gives the R-1 mitigation and the
  zero-GUI idle state; a second language would add a second toolchain and
  packaging for a daemon that is only config parsing and a clock check.
- **Consequences:** The daemon needs a `Pinner` too (to unpin after a
  crash). The overlay no longer needs a hidden root window between
  interrupts. Re-evaluate ADR-002 alternatives (e.g. iced) against this
  model rather than the single-process one.

### ADR-009: layer-shell on non-GNOME Linux, and iced + tiny-skia for the UI
- **Status:** Accepted (supersedes ADR-002)
- **Context:** The GNOME extension only covers GNOME. Most other Wayland
  compositors (Sway, Hyprland, river, labwc, niri, KDE, COSMIC, Umbriel)
  implement `wlr-layer-shell`, which lets a client put a surface on the
  Overlay layer of each output, above fullscreen windows and on every
  workspace, with exclusive keyboard focus. eframe/winit can't create
  layer-shell surfaces; iced can, through `iced_layershell`.
- **Options considered:** (1) `wlr-layer-shell`; (2) `ext-session-lock-v1`,
  the lock-screen protocol (rejected: if the client crashes the
  compositor keeps the session locked by design, the opposite of R-1);
  (3) per-compositor IPC (sway IPC, Hyprland socket; rejected: one
  integration per compositor).
- **Decision:** Use layer-shell when the compositor advertises
  `zwlr_layer_shell_v1`, detected at overlay start; otherwise fall back
  to fullscreen windows + `Pinner` (GNOME extension, Win32). Replace
  egui/eframe with iced 0.14, rendered on the CPU with tiny-skia (no
  wgpu/GL).
- **Consequences:** The platform boundary moves from "a `Pinner` for
  every OS" to "a way to make surfaces"; only the windowed path needs a
  `Pinner`. On layer-shell, an overlay that dies takes its surfaces with
  it, so R-1 can't happen there. The egui bugs behind ADR-002's
  `with_always_on_top` rule (#4091, #4458, R-6) no longer apply. Release
  binary is ~9 MB stripped. `iced_layershell` 0.19.1 needs `winit-core`
  pinned to `0.31.0-beta.2` (see `Cargo.toml`).

### ADR-010: Tray icon with status, edit, reload and quit; no pause or snooze
- **Status:** Accepted
- **Context:** The daemon has no UI: nothing shows it's running or when
  the next interrupt is, and changing the config meant restarting it.
- **Decision:** The daemon shows a tray icon. Tooltip and a disabled
  first menu entry show the next interrupt (or the config error). Menu:
  *Edit config* (opens the file with the default app), *Reload config*,
  *Quit*. No pause, snooze or skip entries (FR-11, ADR-004).
- **Rationale:** Quitting is a deliberate, visible decision; pausing or
  snoozing from the tray would be the one-click escape ADR-004 rules out.
- **Consequences:** Reload follows FR-12: an invalid config is reported
  in the tray and on stderr, and the running one is kept. Entries that
  didn't change keep their fired-today state, so a reload can't fire one
  twice. Quit exits 0, so a startup manager restarting only on failure
  (NFR-3) won't bring it back. Linux uses StatusNotifierItem (`ksni`, on
  the zbus already used for D-Bus), shown by KDE, waybar, noctalia and
  most wlroots bars; with no tray host the daemon runs without one.
  *Edit config* passes the host's XDG activation token to the editor
  so it can take focus on Wayland; hosts that don't send one (noctalia,
  as of 2026-12) leave it unfocused. A token requested from the
  compositor directly didn't help: it isn't tied to the click.
  Windows uses `Shell_NotifyIconW` from a hidden window on its own
  thread; the menu opens on left or right click, and *Edit config*
  falls back to Notepad when `.toml` has no associated app. The icon
  is re-added when Explorer restarts.
- **Icons:** `assets/icons/` holds the app icon (`ais.svg`, `ais.png`) and
  the tray's symbolic set. The tray shows `ais-symbolic`, and
  `ais-soon-symbolic` (amber centre) when the next interrupt is 5
  minutes away or less. The SVGs are embedded and rasterized at runtime
  with `resvg`, which shares iced's `tiny-skia`. Their grey (`#bebebe`)
  only reads on a dark taskbar, so on Windows a light taskbar
  (`SystemUsesLightTheme`) gets them recolored to `#4A4560`, following
  theme changes live. `ais-paused-symbolic` is unused: there's no
  pause (FR-11).

### ADR-011: Linux autostart through a systemd user unit
- **Status:** Accepted
- **Context:** FR-9 needs AIS to start at login and NFR-3 needs it back
  after a crash. GNOME and Umbriel (and wlroots compositors under uwsm)
  start `graphical-session.target`, which also brings `WAYLAND_DISPLAY`
  and the session bus into the systemd user environment.
- **Decision:** Ship `packaging/systemd/ais.service`, wanted by and part
  of `graphical-session.target`, running `~/.cargo/bin/ais` (where `cargo
  install` puts it) with `Restart=on-failure`.
- **Consequences:** Exit codes 78 (`EX_CONFIG`: config or setup
  error) and 64 (`EX_USAGE`: bad arguments) don't restart, since
  retrying can't fix them; Quit exits 0 and doesn't either. A crash restarts it after 5 s; a running overlay
  is killed with the daemon's cgroup, which releases its surfaces (R-1).
  Sessions without `graphical-session.target` must start `ais` from the
  compositor's own autostart. Distro packages would change `ExecStart`
  to `/usr/bin/ais`. Superseded in part by ADR-012: the unit now runs
  `~/.local/bin/ais`, and the packages install and enable it.

### ADR-012: Packaging and autostart through the installers
- **Status:** Accepted
- **Context:** Getting AIS running took a manual `cargo install`, a
  copied unit file and `systemctl` commands, and Windows had no way to
  start it at login at all (FR-9). Users shouldn't need a Rust
  toolchain or to know where each file goes.
- **Decision:** Three ways to install, each of which also sets up
  autostart:
  - **Fedora:** an RPM. `/usr/bin/ais`, the unit in
    `/usr/lib/systemd/user/` (`ExecStart=/usr/bin/ais`), a preset
    enabling it, and the GNOME extension in
    `/usr/share/gnome-shell/extensions/`. `%systemd_user_post` applies
    the preset, so AIS starts at each user's next login. An app
    launcher entry (`ais.desktop`) starts the unit again after Quit.
  - **Other Linux distros:** a tarball (`ais`, the unit, the launcher
    and its icon, the GNOME extension) and an `install.sh` run from the terminal:
    `curl -fsSL https://mawceron.dev/ais/install.sh | bash`.
    It downloads the latest release tarball, checks its SHA-256
    against the release's checksum file, installs `~/.local/bin/ais`,
    the unit in `~/.config/systemd/user/`, and the extension under
    `~/.local/share/gnome-shell/extensions/` on GNOME, then enables
    and starts the unit. No root needed.
  - **Windows:** an NSIS installer, per user and without admin rights,
    into `%LOCALAPPDATA%\Programs\AIS`. It registers a Task Scheduler
    task that starts `ais.exe` at logon, a Start menu entry that runs
    that task (so a second launch doesn't start a second daemon), and
    an entry in "Apps"; its uninstaller removes the task.
- **Rationale:** Each platform's own startup manager stays the one
  that starts AIS (ADR-011 on Linux, Task Scheduler on Windows). The
  installers only put the files in place and register it. The RPM
  and the NSIS installer (`mingw32-nsis`) build on Fedora, next to the
  `ais.exe` cross-build, so no Windows machine is needed to release.
- **Consequences:**
  - The unit in the repo runs `~/.local/bin/ais`, which the install
    script and `cargo install --root ~/.local` both use; the RPM
    rewrites it to `/usr/bin/ais`.
  - The GNOME extension still has to be enabled by each user
    (`gnome-extensions enable`); GNOME doesn't let a package do it.
  - `install.sh` lives in this repo (`packaging/install.sh`); each
    release copies it to the `ais/` folder of the `mawceron.github.io`
    site repo, which GitHub Pages serves at `mawceron.dev`.
  - Releases go to GitHub Releases: the RPM, the tarball with its
    checksum file, and the Windows installer. They're built locally
    and uploaded with `gh` until there's CI (§9).
  - A binary linked on Fedora needs Fedora's glibc, too new for
    Debian stable or Ubuntu LTS. The tarball is built in podman with
    the `manylinux2014` image (glibc 2.17), so it runs on any distro
    with glibc 2.17 or newer; verified on Debian 11.
  - x86_64 only for now.
  - Task Scheduler's restart-on-failure only covers a task that
    fails to launch, not a process that crashes or is killed (tested).
    So on Windows plain `ais.exe` is a supervisor: it runs
    `ais.exe daemon` and restarts it 5 s after it ends, except on exit
    0, 64 or 78, the same policy as the systemd unit. Ending both
    processes (e.g. "End process tree") stops AIS, as deliberately as
    Quit.

## 8. Risks and open issues

| ID | Risk/Issue | Notes |
|---|---|---|
| R-1 | If the core process crashes while an overlay is pinned above-everything, there's no independent timeout to release the pin (Linux: extension-side; Windows: less severe since no separate process holds the pin state). | Mitigated twice: the daemon unpins when the overlay exits abnormally (ADR-008, §5.3), and on Linux the extension drops a pin as soon as its window goes away (§5.1), so even if daemon and overlay both die nothing stays blocked. |
| R-2 | GNOME Shell extension APIs have changed across versions (e.g. the GNOME 45 ES module change). Compatibility commitment is for Fedora 44's shipped GNOME version, GNOME 50, only. | Documented in NFR-10; no multi-version support planned yet. |
| R-3 | A fullscreen, forced, 8-second unskippable block could be disruptive in certain contexts (e.g., during a call/screen-share). | Out of scope by owner's request, noted for completeness — no override planned. |
| R-4 | Exact `Meta`/`Shell` GJS API calls are drafted from general knowledge, not yet verified against a live GNOME 50 Shell API reference. | To be verified during implementation. |
| R-5 | Exact Win32 API behavior for borderless-fullscreen-topmost across multiple monitors (DPI scaling, taskbar auto-hide interactions) is drafted from general knowledge. | Closed: verified on Windows. Two monitors and the taskbar are covered, also at 125% scaling, and an auto-hiding taskbar stays hidden. |
| R-7 | A low-level keyboard hook only blocks keys that reach it, and another program's hook can see them first. On a clean Windows install with RustDesk running, Alt+Tab opened the task switcher before reaching AIS's hook (the Windows key was blocked). RustDesk's source has such a hook. | Accepted. Not reproducible without RustDesk running; to be confirmed at the machine. If it matters, take the foreground back whenever it leaves the overlay. |
| R-6 | egui issue #4458: `with_always_on_top` causes incorrect rendering when window size equals screen size — exactly the case for every overlay window here. | Closed: egui was replaced by iced (ADR-009). |

## 9. Explicitly deferred

- Blocking GNOME Shell keybindings (Alt+Tab, workspace switching) from
  the extension while an overlay is pinned (FR-8 on GNOME).
- Tray icon on GNOME (needs the AppIndicator extension, or an indicator
  in our own extension).
- Packages for distros other than Fedora (deb, AUR, Flatpak) and for
  architectures other than x86_64; the tarball covers them (ADR-012).
- Any config fields beyond `time`/`message` (recovery duration, button
  size, color).
- CI/build pipeline for producing both platform binaries.

---
*This is a planning artifact. No implementation should be assumed to exist
until explicitly requested and separately authorized.*
