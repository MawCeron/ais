#!/bin/sh
# Installs AIS for the current user from the latest GitHub release
# (ADR-012), no root needed:
#
#   curl -fsSL https://mawceron.dev/ais/install.sh | bash
#
# Run again to update. `... | bash -s -- --uninstall` removes it (the
# config in ~/.config/ais is kept).
set -eu

repo=MawCeron/ais
bin="$HOME/.local/bin/ais"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
unit="$config/systemd/user/ais.service"
desktop="$data/applications/ais.desktop"
icon="$data/icons/hicolor/scalable/apps/ais.svg"
extension="$data/gnome-shell/extensions/ais@mawceron.dev"

say() { printf 'ais: %s\n' "$*"; }
die() { say "$*" >&2; exit 1; }
has_systemd() { command -v systemctl >/dev/null && systemctl --user show-environment >/dev/null 2>&1; }

if [ "${1:-}" = "--uninstall" ]; then
    if has_systemd; then
        systemctl --user disable --now ais.service 2>/dev/null || true
    fi
    rm -rf "$bin" "$unit" "$desktop" "$icon" "$extension"
    has_systemd && systemctl --user daemon-reload
    say "removed; your config in $config/ais was kept"
    exit 0
fi

[ "$(uname -m)" = x86_64 ] || die "only x86_64 is supported for now"
for tool in curl tar sha256sum; do
    command -v "$tool" >/dev/null || die "needs $tool"
done

# AIS_VERSION and AIS_BASE_URL override the release, for testing.
if [ -z "${AIS_VERSION:-}" ]; then
    latest=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest")
    tag=${latest##*/}
    [ "$tag" != latest ] && [ "$tag" != releases ] || die "no release published yet"
    AIS_VERSION=${tag#v}
fi
base="${AIS_BASE_URL:-https://github.com/$repo/releases/download/v$AIS_VERSION}"
name="ais-$AIS_VERSION-x86_64-linux"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
say "downloading $name"
curl -fsSL -o "$tmp/$name.tar.gz" "$base/$name.tar.gz"
curl -fsSL -o "$tmp/$name.tar.gz.sha256" "$base/$name.tar.gz.sha256"
(cd "$tmp" && sha256sum -c --quiet "$name.tar.gz.sha256") || die "checksum mismatch, nothing installed"
tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
src="$tmp/$name"

install -Dm755 "$src/ais" "$bin"
install -Dm644 "$src/ais.service" "$unit"
install -Dm644 "$src/ais.desktop" "$desktop"
install -Dm644 "$src/ais.svg" "$icon"
case "${XDG_CURRENT_DESKTOP:-}" in
*GNOME*)
    rm -rf "$extension"
    mkdir -p "$extension"
    cp "$src/gnome-extension/"* "$extension/"
    say "GNOME: log out and back in, then run: gnome-extensions enable ais@mawceron.dev"
    ;;
esac
say "installed $bin"

# Never overwrite an existing config. The starter one is valid but has
# no interrupts, so AIS can start right away without surprising anyone.
if [ ! -f "$config/ais/config.toml" ]; then
    mkdir -p "$config/ais"
    cat > "$config/ais/config.toml" <<'TOML'
# AIS schedule. Add one [[interrupt]] block per interrupt, then use
# "Reload config" in the tray menu. For example:
#
# [[interrupt]]
# time = "12:30"
# message = "Lunch time. Step away."
TOML
    say "created $config/ais/config.toml: add your interrupts there (tray menu > Edit config)"
fi

if ! has_systemd; then
    say "no systemd user session: start ais from your compositor's autostart"
    exit 0
fi
systemctl --user daemon-reload
systemctl --user enable ais.service >/dev/null 2>&1
if systemctl --user is-active --quiet graphical-session.target; then
    systemctl --user restart ais.service
    say "running; it also starts at each login"
else
    say "enabled; no graphical session here, so it starts at your next login"
fi
