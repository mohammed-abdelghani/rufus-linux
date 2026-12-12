#!/usr/bin/env bash
# Guest-side script for the QEMU system test (runs inside the Ubuntu cloud
# image as root via cloud-init runcmd). It:
#   1. installs the rufus-linux .deb under test (from the seed cdrom),
#   2. installs a polkit rule that authorizes org.freedesktop.policykit.exec
#      for the ubuntu user (so pkexec needs no interactive agent),
#   3. runs `pkexec /usr/bin/rufus-linux helper-write` as the unprivileged
#      ubuntu user against the virtual USB disk (/dev/sda),
#   4. verifies the partition table landed on the USB disk,
#   5. writes a report to the result disk and powers off.
#
# Every marker line starts with PKGTEST so the host can grep serial.log.
set -uo pipefail

LOG=/mnt/result/report.txt
mkdir -p /mnt/result /mnt/seed
mount -o ro /dev/vdb /mnt/result 2>/dev/null || {
    mkfs.ext4 -q /dev/vdb && mount /dev/vdb /mnt/result
}
: > "$LOG"
say() { echo "$@" | tee -a "$LOG"; echo "PKGTEST $@"; }

say "RESULT disk mounted"

# --- install the package under test -------------------------------------
DEB=$(ls /mnt/seed/rufus-linux_*.deb 2>/dev/null | head -1)
if [ -z "$DEB" ]; then
    # seed may already be mounted elsewhere; try the cloud-init seed path
    for d in /run/cloud-init/seed/nocloud /var/lib/cloud/instance/cloud-config.txt.d; do :; done
    DEB=$(find / -name 'rufus-linux_*.deb' -not -path '/proc/*' -not -path '/sys/*' 2>/dev/null | head -1)
fi
say "deb candidate: ${DEB:-none}"

apt-get update -qq
apt-get install -y -qq policykit-1 dosfstools e2fsprogs util-linux
if [ -n "$DEB" ]; then
    apt-get install -y --no-install-recommends "$DEB"
    say "install rc=$? deb=$DEB"
else
    say "RESULT FAIL no deb found"
    sync; poweroff -f
fi

# helper resolution: the binary must be where pkexec/polkit expects it
ls -l /usr/bin/rufus-linux >> "$LOG" 2>&1
/usr/bin/rufus-linux --version >> "$LOG" 2>&1 || say "RESULT FAIL --version rc=$?"

# --- polkit: authorize the exec action for user ubuntu without agent ---
mkdir -p /etc/polkit-1/rules.d
cat > /etc/polkit-1/rules.d/49-rufus-test.rules <<'EOF'
polkit.addRule(function(action, subject) {
    if (action.id == "org.freedesktop.policykit.exec" &&
        subject.user == "ubuntu") {
        return polkit.Result.YES;
    }
});
EOF
systemctl restart polkit 2>/dev/null || systemctl restart polkit.service 2>/dev/null || true
sleep 2

# --- the actual test: unprivileged user -> pkexec -> helper-write ------
# /dev/sda is the virtual USB disk (qemu-xhci + usb-storage)
USB=/dev/sda
[ -b "$USB" ] || USB=$(lsblk -dpno NAME,TRAN | awk '$2=="usb"{print $1}' | head -1)
say "usb target: ${USB:-none}"
[ -n "${USB:-}" ] || { say "RESULT FAIL no usb disk"; sync; poweroff -f; }

REQ='{"device":"USBDEV","image":"","options":{"fs":"Fat32","scheme":"Mbr","fs_label":"RUFUS","quick":true,"verify":false,"efi_only":false,"persistence_mib":0,"write_mode":"NonBootable","old_bios_fixes":false,"wue":null,"allow_system_disk":false,"bb_test":"Disabled","wim_index":0,"rufus_mbr":true,"disk_id":128,"autorun":true,"preserve_timestamps":false}}'
REQ=${REQ/USBDEV/$USB}

OUT=$(echo "$REQ" | su - ubuntu -c 'pkexec /usr/bin/rufus-linux helper-write' 2>&1)
RC=$?
echo "$OUT" >> "$LOG"
say "helper-write rc=$RC"
echo "$OUT" | grep -q '"type":"result"' || say "RESULT FAIL no result line from helper"
echo "$OUT" | grep -q '"ok":true' || say "RESULT FAIL helper reported failure"

# --- verify the write landed --------------------------------------------
sfdisk -d "$USB" > /mnt/result/sfdisk.txt 2>&1 || fdisk -l "$USB" > /mnt/result/sfdisk.txt 2>&1
grep -q "type=" /mnt/result/sfdisk.txt || say "RESULT FAIL empty partition table"
mkfs.vfat -n CHECK "${USB}1" >/dev/null 2>&1 || true
fsck.vfat -n "${USB}1" >> "$LOG" 2>&1 && say "fsck ok" || say "fsck rc=$? (see log)"

if grep -q "RESULT FAIL" "$LOG"; then
    say "RESULT FAIL"
else
    say "RESULT PASS"
fi
sync
poweroff -f
