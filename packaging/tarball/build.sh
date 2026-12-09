#!/bin/sh
# Builds the portable Linux tarball (ADR-012) into target/dist/: ais built
# against glibc 2.17 inside manylinux2014, so it runs on any distro from
# 2014 on, plus the unit, launcher, icon and GNOME extension.
set -eu
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
image=quay.io/pypa/manylinux2014_x86_64

# Rust and the crate cache live in named volumes, so only the first run
# downloads them.
podman run --rm --security-opt label=disable \
    -v "$PWD:/src" -w /src \
    -v ais-rustup:/root/.rustup -v ais-cargo:/root/.cargo \
    "$image" sh -euc '
        # smithay-client-toolkit probes xkbcommon with pkg-config at build
        # time; the binary still only loads it at run time.
        yum install -y -q libxkbcommon-devel >/dev/null
        [ -x /root/.cargo/bin/cargo ] ||
            curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
        /root/.cargo/bin/rustup update stable --no-self-update >/dev/null
        /root/.cargo/bin/cargo build --release --locked --target-dir target/glibc
    '

name="ais-$version-x86_64-linux"
stage="target/dist/$name"
rm -rf "$stage"
mkdir -p "$stage"
cp target/glibc/release/ais packaging/systemd/ais.service packaging/ais.desktop \
    assets/icons/ais.svg LICENSE README.md "$stage/"
cp -r gnome-extension "$stage/"
tar -C target/dist -czf "target/dist/$name.tar.gz" "$name"
rm -rf "$stage"
(cd target/dist && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
ls target/dist/"$name".tar.gz*
