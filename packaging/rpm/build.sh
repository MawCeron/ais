#!/bin/sh
# Builds the RPM into target/rpm/ from the working tree's files (tracked
# and untracked, minus what .gitignore excludes).
set -eu
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^Version: *//p' packaging/rpm/ais.spec)
top="$PWD/target/rpm"
mkdir -p "$top/SOURCES"
git ls-files -co --exclude-standard -z |
    tar --null -T - --transform "s|^|ais-$version/|" -czf "$top/SOURCES/ais-$version.tar.gz"
rpmbuild -bb --define "_topdir $top" packaging/rpm/ais.spec
find "$top/RPMS" -name '*.rpm'
