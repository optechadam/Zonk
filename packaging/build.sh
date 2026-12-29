#!/bin/sh
# Puts Zonk in a package for Debian: packaging/build.sh <program> <version> <architecture> <folder>
set -eu

program=$1 version=$2 architecture=$3 folder=$4
from=$(dirname "$0")
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"

put() { install -D -m "$1" "$2" "$root/$3"; }
put 755 "$program" usr/bin/zonk
put 644 "$from/zonk.service" usr/lib/systemd/system/zonk.service
put 644 "$from/zonk-name.service" usr/lib/systemd/system/zonk-name.service
put 644 "$from/zonk-strip.service" usr/lib/systemd/system/zonk-strip.service
put 644 "$from/zonk.sysusers" usr/lib/sysusers.d/zonk.conf
put 644 "$from/zonk.toml" etc/zonk/zonk.toml
put 644 "$from/settings.toml" usr/share/zonk/settings.toml
put 755 "$from/boot-config.sh" usr/share/zonk/boot-config.sh
put 755 "$from/services.sh" usr/share/zonk/services.sh
put 644 "$from/debian/copyright" usr/share/doc/zonk/copyright
put 644 "$from/../LICENSE" usr/share/doc/zonk/LICENSE
for font in "$from"/../brand/fonts/*-OFL.txt; do
    put 644 "$font" "usr/share/doc/zonk/fonts/$(basename "$font")"
done

size=$(du -k -s "$root" | cut -f 1)
mkdir -p "$root/DEBIAN" "$folder"
sed -e "s/@VERSION@/$version/" -e "s/@ARCHITECTURE@/$architecture/" -e "s/@SIZE@/$size/" \
    "$from/debian/control" > "$root/DEBIAN/control"
# Changes made to this file survive an update.
echo /etc/zonk/zonk.toml > "$root/DEBIAN/conffiles"
for script in postinst prerm postrm; do
    put 755 "$from/debian/$script" "DEBIAN/$script"
done

# Debian's dpkg can read this kind of compression everywhere.
dpkg-deb --root-owner-group -Zxz --build "$root" "$folder/zonk_${version}_$architecture.deb"
