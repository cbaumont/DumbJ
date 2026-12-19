#!/usr/bin/env bash
# Builds the Fedora RPM into target/rpm/: a release build of the app, the desktop entry,
# AppStream metadata, icons and licences, packaged by packaging/dumbj.spec.
# Needs rpm-build, desktop-file-utils and libappstream-glib.
#
# Usage: scripts/build-rpm.sh [--no-build]
#   --no-build  package the existing target/release/dumbj
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

if [ "${1:-}" != --no-build ]; then
    cargo build --release --locked -p dumbj-app
fi

version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
release="1.$(git log -1 --format=%cd --date=format:%Y%m%d)git$(git rev-parse --short HEAD)"
out="$root/target/rpm"
stage="$out/stage/dumbj-$version"
rm -rf "$out"
mkdir -p "$stage" "$out/SOURCES"

cp target/release/dumbj packaging/dumbj.desktop packaging/io.github.cbaumont.DumbJ.metainfo.xml \
    LICENSE THIRD_PARTY_LICENSES "$stage/"
cp -r assets/logo/hicolor "$stage/"
tar -czf "$out/SOURCES/dumbj-$version.tar.gz" -C "$out/stage" "dumbj-$version"

rpmbuild -bb packaging/dumbj.spec \
    --define "_topdir $out" \
    --define "dumbj_version $version" \
    --define "dumbj_release $release"
find "$out/RPMS" -name '*.rpm'
