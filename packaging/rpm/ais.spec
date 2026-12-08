# Built from this repo with packaging/rpm/build.sh (ADR-012). Crates are
# fetched by cargo at build time, so this builds with rpmbuild, not mock.

# The release profile strips the binary already.
%global debug_package %{nil}

Name:           ais
Version:        0.1.0
Release:        1%{?dist}
Summary:        Fullscreen, unskippable interrupts at fixed times of day
License:        MIT
URL:            https://github.com/MawCeron/ais
Source0:        %{name}-%{version}.tar.gz

ExclusiveArch:  x86_64
BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  systemd-rpm-macros
BuildRequires:  desktop-file-utils

%description
AIS covers every monitor at the times you configure. The button to
dismiss it shows up after 8 seconds, at a random spot on a random
monitor, and the keyboard stays blocked meanwhile. No pause or snooze.

%prep
%autosetup

%build
cargo build --release --locked

%install
install -Dm755 target/release/ais %{buildroot}%{_bindir}/ais
install -Dm644 packaging/systemd/ais.service %{buildroot}%{_userunitdir}/ais.service
sed -i 's|^ExecStart=.*|ExecStart=%{_bindir}/ais|' %{buildroot}%{_userunitdir}/ais.service
install -d %{buildroot}%{_userpresetdir}
echo 'enable ais.service' > %{buildroot}%{_userpresetdir}/80-ais.preset
install -Dm644 -t %{buildroot}%{_datadir}/gnome-shell/extensions/ais@mawceron.github.io \
    gnome-extension/extension.js gnome-extension/metadata.json
# A launcher to start it again after Quit.
desktop-file-install --dir=%{buildroot}%{_datadir}/applications packaging/ais.desktop
install -Dm644 assets/icons/ais.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/ais.svg

%post
# Enables the unit for every user through the preset; it starts at
# their next login.
%systemd_user_post ais.service

%preun
%systemd_user_preun ais.service

%files
%license LICENSE
%doc README.md
%{_bindir}/ais
%{_userunitdir}/ais.service
%{_userpresetdir}/80-ais.preset
%{_datadir}/gnome-shell/extensions/ais@mawceron.github.io/
%{_datadir}/applications/ais.desktop
%{_datadir}/icons/hicolor/scalable/apps/ais.svg
