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
for file in usr/bin/zonk etc/zonk/zonk.toml usr/lib/systemd/system/zonk-strip.service usr/share/zonk/settings.toml \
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

# Settings in config.txt: each added once, kept off if turned off, and removed cleanly.
boot=$root/usr/share/zonk/boot-config.sh
[ -x "$boot" ] || fail "boot-config.sh can't be run"
config=$work/config.txt
printf 'dtparam=i2c_arm=on\n[pi5]\ndtoverlay=nospi10\n[all]\n' > "$config"
cp "$config" "$work/before.txt"
said=$("$boot" add "$config")
[ "$said" = "Restart the Pi once, so a servo can use the PWM socket." ] || fail "no word about restarting: $said"
said=$("$boot" add "$config")
[ -z "$said" ] || fail "adding again said: $said"
[ "$(grep -c '^gpio=5,6=pd$' "$config")" = 1 ] || fail "D5 isn't pulled down exactly once"
[ "$(grep -c '^dtoverlay=pwm,pin=12,func=4$' "$config")" = 1 ] || fail "the PWM isn't on exactly once"
[ "$(grep -c '^\[all\]$' "$config")" = 3 ] || fail "a setting might apply to one model only"
[ "$(tail -n 1 "$config")" = dtoverlay=pwm,pin=12,func=4 ] || fail "the PWM isn't last"
grep -qx 'dtoverlay=nospi10' "$config" || fail "a line was lost"
sed -i 's/^gpio=5,6=pd$/#gpio=5,6=pd/; s/^dtoverlay=pwm,pin=12,func=4$/#&/' "$config"
"$boot" add "$config" > /dev/null
! grep -q '^gpio=5,6=pd$' "$config" || fail "turning D5 quiet off didn't last"
! grep -q '^dtoverlay=pwm' "$config" || fail "turning the PWM off didn't last"
"$boot" remove "$config"
cmp -s "$config" "$work/before.txt" || fail "removing them changed other lines"
"$boot" remove "$config"
# A Pi that had only the D5 setting, from before the servo, gets the PWM too.
printf 'dtparam=i2c_arm=on\n\n[all]\n# Zonk: keeps socket D5 quiet while the Pi starts. To stop it, put # in front of the next line.\ngpio=5,6=pd\n' > "$config"
"$boot" add "$config" > /dev/null
[ "$(grep -c '^gpio=5,6=pd$' "$config")" = 1 ] || fail "an update added D5 twice"
grep -qx 'dtoverlay=pwm,pin=12,func=4' "$config" || fail "an update didn't add the PWM"
# Removing the package takes the lines out while the script that does it is still there. An update
# leaves them.
mkdir -p "$root/boot/firmware"
cp "$work/before.txt" "$root/boot/firmware/config.txt"
"$boot" add "$root/boot/firmware/config.txt" > /dev/null
DPKG_ROOT=$root "$root/DEBIAN/prerm" upgrade 1.2.4
grep -qx 'gpio=5,6=pd' "$root/boot/firmware/config.txt" || fail "an update took the lines out of config.txt"
DPKG_ROOT=$root "$root/DEBIAN/prerm" remove
cmp -s "$root/boot/firmware/config.txt" "$work/before.txt" || fail "removing the package left its lines in config.txt"
# A Pi with no config.txt can still remove the package.
rm "$root/boot/firmware/config.txt"
DPKG_ROOT=$root "$root/DEBIAN/prerm" remove
# What runs after the files are removed can't use one of them.
! grep -q '/usr/share/zonk' "$root/DEBIAN/postrm" || fail "postrm uses a file that is gone by then"
"$boot" add "$work/missing.txt"
[ ! -e "$work/missing.txt" ] || fail "a missing config.txt was made"
! "$boot" sideways "$config" 2>/dev/null || fail "a wrong action was accepted"

# systemd ignores settings it doesn't know, so a spelling mistake has to be caught here.
for unit in "$root"/usr/lib/systemd/system/*.service; do
    sed 's|/usr/bin/zonk|/bin/true|' "$unit" > "$work/$(basename "$unit")"
done
said=$(systemd-analyze verify --man=no "$work/zonk.service" "$work/zonk-name.service" \
    "$work/zonk-strip.service" 2>&1 | grep -F "$work" || true)
[ -z "$said" ] || fail "$said"

# Every service in the package is turned on when it is installed, and off when it is removed.
for unit in "$root"/usr/lib/systemd/system/*.service; do
    name=$(basename "$unit")
    grep 'systemctl enable' "$root/DEBIAN/postinst" | grep -qw "$name" || fail "$name isn't turned on"
    grep 'systemctl disable' "$root/DEBIAN/prerm" | grep -qw "$name" || fail "$name isn't turned off"
done
grep -q 'systemctl restart zonk-strip.service' "$root/DEBIAN/postinst" ||
    fail "the strip helper isn't started"
# The Zonk service can reach the helper's socket: the helper's group is Zonk's own.
grep -qx 'Group=zonk' "$root/usr/lib/systemd/system/zonk-strip.service" ||
    fail "the zonk group can't reach the strip helper"
grep -qx 'RuntimeDirectoryMode=0750' "$root/usr/lib/systemd/system/zonk-strip.service" ||
    fail "the strip helper's folder isn't kept to its group"
# The teacher's folders for module files and pathways are made on the SD card.
for folder in modules pathways; do
    grep 'mkdir -p' "$root/DEBIAN/postinst" | grep -qw "/boot/firmware/zonk/$folder" ||
        fail "zonk/$folder isn't made on the SD card"
done

echo "The package is fine."
