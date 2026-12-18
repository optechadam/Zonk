#!/bin/sh
# Checks the package without installing it: packaging/test.sh
set -eu

here=$(dirname "$0")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
    echo "The package is wrong: $1" >&2
    exit 1
}

# Any program will do, because it isn't run.
"$here/build.sh" /bin/true 1.2.3 all "$work" > /dev/null
package=$work/zonk_1.2.3_all.deb
root=$work/root
dpkg-deb --raw-extract "$package" "$root"

[ "$(dpkg-deb --field "$package" Version)" = 1.2.3 ] || fail "the version isn't filled in"
! grep -q '@[A-Z]*@' "$root/DEBIAN/control" || fail "something isn't filled in"
[ "$(dpkg-deb --contents "$package" | grep -vc root/root)" = 0 ] || fail "not everything is root's"
for file in usr/bin/zonk etc/zonk/zonk.toml usr/share/zonk/settings.toml \
    usr/lib/sysusers.d/zonk.conf usr/share/doc/zonk/LICENSE usr/share/doc/zonk/copyright \
    usr/share/doc/zonk/fonts/Rubik-OFL.txt; do
    [ -f "$root/$file" ] || fail "$file is missing"
done
while read -r file; do
    [ -f "$root/$file" ] || fail "$file should survive an update, but isn't there"
done < "$root/DEBIAN/conffiles"
for script in postinst prerm postrm; do
    sh -n "$root/DEBIAN/$script"
    [ -x "$root/DEBIAN/$script" ] || fail "$script can't be run"
done

# Keeping D5 quiet at startup: added once, kept off if turned off, and removed cleanly.
quiet=$root/usr/share/zonk/quiet-pins.sh
[ -x "$quiet" ] || fail "quiet-pins.sh can't be run"
config=$work/config.txt
printf 'dtparam=i2c_arm=on\n[pi5]\ndtoverlay=nospi10\n[all]\n' > "$config"
cp "$config" "$work/before.txt"
"$quiet" add "$config"
"$quiet" add "$config"
[ "$(grep -c '^gpio=5,6=pd$' "$config")" = 1 ] || fail "D5 isn't pulled down exactly once"
[ "$(tail -n 1 "$config")" = gpio=5,6=pd ] || fail "the pull isn't last"
[ "$(tail -n 3 "$config" | head -n 1)" = "[all]" ] || fail "the pull might apply to one model only"
grep -qx 'dtoverlay=nospi10' "$config" || fail "a line was lost"
sed -i 's/^gpio=5,6=pd$/#gpio=5,6=pd/' "$config"
"$quiet" add "$config"
! grep -q '^gpio=5,6=pd$' "$config" || fail "turning it off didn't last"
"$quiet" remove "$config"
cmp -s "$config" "$work/before.txt" || fail "removing it changed other lines"
"$quiet" remove "$config"
"$quiet" add "$work/missing.txt"
[ ! -e "$work/missing.txt" ] || fail "a missing config.txt was made"
! "$quiet" sideways "$config" 2>/dev/null || fail "a wrong action was accepted"

# systemd ignores settings it doesn't know, so a spelling mistake has to be caught here.
for unit in "$root"/usr/lib/systemd/system/*.service; do
    sed 's|/usr/bin/zonk|/bin/true|' "$unit" > "$work/$(basename "$unit")"
done
said=$(systemd-analyze verify --man=no "$work/zonk.service" "$work/zonk-name.service" 2>&1 |
    grep -F "$work" || true)
[ -z "$said" ] || fail "$said"

echo "The package is fine."
