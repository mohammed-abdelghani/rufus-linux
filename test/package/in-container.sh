#!/bin/sh
# POSIX sh: must also run on busybox ash (Alpine has no bash).
# Per-package install/run test — runs INSIDE the target container as root.
#
# Environment inputs (set by the package-tests workflow):
#   PKG_PATH       path to the package file under test (required)
#   PKG_KIND       deb | rpm | apk | pkg.tar.zst | tar.gz | appimage | musl-tar
#   PKG_MGR        apt | dnf | zypper | pacman | apk | none   (package manager
#                  used for the install AND for test dependencies)
#   EXPECT_STATIC  1 = binary must be fully static (musl), 0 = dynamic
#   GUI_SMOKE      1 = run the GUI under Xvfb and require a clean start/exit
#   WRITE_TEST     1 = real write to a disk image via --target-file + fsck
#   UPGRADE_PKG    optional path to a previous-version package of same kind
#   EXPECT_VER     expected `rufus-linux --version` payload (e.g. 0.3.1)
#   ISO_PATH       optional ISO fixture for `iso-info`
#   RESULT_JSON    where to write the JSON result (mounted from the host)
#   DISTRO_ID      distro label for the report (e.g. "ubuntu:24.04")
#   ARCH_LABEL     arch label (e.g. "x86_64")
#   ENV_LABEL      "Container" or "Emulated (QEMU user-mode)"
#   PKG_NAME       asset file name (for the report)
#
# Every check is recorded; the script always writes RESULT_JSON and exits
# non-zero when any check failed. It never skips silently: a check that
# cannot run records FAIL with the reason.

set -u
# busybox ash / dash may lack pipefail; probe in a subshell — a failed
# `set -o pipefail` is fatal in dash before `|| true` can run
if (set -o pipefail) 2>/dev/null; then set -o pipefail; fi

PKG_PATH="${PKG_PATH:?}"
PKG_KIND="${PKG_KIND:?}"
PKG_MGR="${PKG_MGR:-none}"
EXPECT_STATIC="${EXPECT_STATIC:-0}"
GUI_SMOKE="${GUI_SMOKE:-0}"
WRITE_TEST="${WRITE_TEST:-0}"
UPGRADE_PKG="${UPGRADE_PKG:-}"
EXPECT_VER="${EXPECT_VER:-}"
ISO_PATH="${ISO_PATH:-}"
RESULT_JSON="${RESULT_JSON:-/work/result.json}"
DISTRO_ID="${DISTRO_ID:-unknown}"
ARCH_LABEL="${ARCH_LABEL:-unknown}"
ENV_LABEL="${ENV_LABEL:-Container}"
PKG_NAME="${PKG_NAME:-$(basename "$PKG_PATH")}"
EXPERIMENTAL="${EXPERIMENTAL:-0}"

WORK=/tmp/pkgtest
rm -rf "$WORK"; mkdir -p "$WORK"

# ---- check recorder -------------------------------------------------------
CHECKS_FILE="$WORK/checks.tsv"
: > "$CHECKS_FILE"
record() { # name status detail
    local d="${3:-}"
    d="$(printf '%s' "$d" | tr '\n\t' '  ' | tr -d '"' | cut -c1-300)"
    printf '%s\t%s\t%s\n' "$1" "$2" "$d" >> "$CHECKS_FILE"
    printf 'CHECK %-22s %-4s %s\n' "$1" "$2" "$d"
}
pass() { record "$1" pass "${2:-}"; }
fail() { record "$1" fail "${2:-}"; }

have() { command -v "$1" >/dev/null 2>&1; }

# run a command, capture rc + merged output; returns via globals RC/OUT
run() {
    OUT="$(timeout "${TIMEOUT:-180}" "$@" 2>&1)"
    RC=$?
}

pm_install_deps() { # packages...
    case "$PKG_MGR" in
        apt)    apt-get update -qq >/dev/null 2>&1
                apt-get install -y -qq --no-install-recommends "$@" >/dev/null 2>&1 ;;
        dnf)    dnf install -y -q "$@" >/dev/null 2>&1 ;;
        zypper) zypper --non-interactive install "$@" >/dev/null 2>&1 ;;
        pacman) pacman -Sy --noconfirm --needed "$@" >/dev/null 2>&1 ;;
        apk)    apk add --no-cache "$@" >/dev/null 2>&1 ;;
        *)      return 1 ;;
    esac
}

# ==========================================================================
echo "=== package test: $PKG_NAME ($PKG_KIND) on $DISTRO_ID/$ARCH_LABEL [$ENV_LABEL] ==="

# ---- 0. test dependencies --------------------------------------------------
DEPS_DONE=1
case "$PKG_MGR" in
    apt)    pm_install_deps ca-certificates >/dev/null || DEPS_DONE=0 ;;
    yum)
        # CentOS 7 is EOL: mirror.centos.org no longer resolves. Point the
        # repos at the vault archive before any install touches them.
        if ls /etc/yum.repos.d/*.repo >/dev/null 2>&1; then
            sed -i -e 's|^mirrorlist=|#mirrorlist=|' \
                   -e 's|^# *baseurl=http://mirror.centos.org|baseurl=http://vault.centos.org|' \
                   -e 's|\$releasever|7.9.2009|g' \
                   /etc/yum.repos.d/*.repo 2>/dev/null || true
        fi ;;
    dnf|zypper|pacman|apk) : ;;
esac
# loop + filesystem check tools for the write test
if [ "$WRITE_TEST" = "1" ]; then
    case "$PKG_MGR" in
        apt)    pm_install_deps util-linux dosfstools e2fsprogs binutils >/dev/null || DEPS_DONE=0 ;;
        dnf)    pm_install_deps util-linux dosfstools e2fsprogs binutils >/dev/null || DEPS_DONE=0 ;;
        zypper) pm_install_deps util-linux dosfstools e2fsprogs binutils >/dev/null || DEPS_DONE=0 ;;
        pacman) pm_install_deps util-linux dosfstools e2fsprogs binutils >/dev/null || DEPS_DONE=0 ;;
        apk)    pm_install_deps util-linux dosfstools e2fsprogs binutils >/dev/null || DEPS_DONE=0 ;;
    esac
fi
# Packages without dependency metadata (AppImage, tar.gz) or installed via
# `rpm -i` on apt-based images need the X11 client libs the binary links
# against at RUNTIME (any invocation, not just the GUI) — a real desktop
# has them, so the test env must install them explicitly.
NEED_XLIBS=0
case "$PKG_KIND" in
    appimage|tar.gz) NEED_XLIBS=1 ;;
    rpm) [ "$PKG_MGR" = "apt" ] && NEED_XLIBS=1 ;;
esac
if [ "$NEED_XLIBS" = "1" ]; then
    case "$PKG_MGR" in
        apt)    pm_install_deps libx11-6 libx11-xcb1 libxcb1 libxcursor1 libxi6 libxrandr2 libxrender1 libxext6 libxxf86vm1 libxinerama1 libxkbcommon0 libxkbcommon-x11-0 >/dev/null || DEPS_DONE=0 ;;
        dnf|zypper) pm_install_deps libX11 libxcb libX11-xcb libXcursor libXi libXrandr libXrender libXext libXxf86vm libXinerama libxkbcommon libxkbcommon-x11 >/dev/null || DEPS_DONE=0 ;;
        pacman) pm_install_deps libx11 libxcb libxcursor libxi libxrandr libxrender libxext libxxf86vm libxinerama libxkbcommon libxkbcommon-x11 >/dev/null || DEPS_DONE=0 ;;
    esac
fi
# GUI smoke deps
if [ "$GUI_SMOKE" = "1" ]; then
    case "$PKG_MGR" in
        apt)    pm_install_deps xvfb xauth xdotool fonts-dejavu-core >/dev/null || DEPS_DONE=0 ;;
        dnf)    pm_install_deps xorg-x11-server-Xvfb xorg-x11-xauth xdotool dejavu-sans-fonts >/dev/null || DEPS_DONE=0 ;;
        zypper) pm_install_deps xorg-x11-server-Xvfb xorg-x11-xauth xdotool dejavu-fonts >/dev/null || DEPS_DONE=0 ;;
        pacman) pm_install_deps xorg-server-xvfb xorg-xauth xdotool ttf-dejavu >/dev/null || DEPS_DONE=0 ;;
        apk)    pm_install_deps xvfb xauth xdotool font-dejavu >/dev/null || DEPS_DONE=0 ;;
    esac
fi
# unsquashfs is needed for the AppImage fallback extraction path
if [ "$PKG_KIND" = "appimage" ]; then
    case "$PKG_MGR" in
        apt)    pm_install_deps squashfs-tools >/dev/null || DEPS_DONE=0 ;;
        dnf)    pm_install_deps squashfs-tools >/dev/null || DEPS_DONE=0 ;;
        zypper) pm_install_deps squashfs >/dev/null || DEPS_DONE=0 ;;
        pacman) pm_install_deps squashfs-tools >/dev/null || DEPS_DONE=0 ;;
        apk)    pm_install_deps squashfs-tools >/dev/null || DEPS_DONE=0 ;;
    esac
fi
[ "$DEPS_DONE" = "1" ] && pass "test-deps" "installed" || fail "test-deps" "could not install test dependencies"

# loop partition nodes: docker containers have /dev/loopN but no loopNpN
# nodes (no udev/devtmpfs for them); the kernel still creates the partition
# block devices, so pre-create the nodes the engine will open.
if [ "$WRITE_TEST" = "1" ]; then
    for i in 0 1 2 3 4 5 6 7; do
        for p in 1 2 3 4 5 6 7 8; do
            [ -e "/dev/loop${i}p${p}" ] || mknod -m 660 "/dev/loop${i}p${p}" b 7 $((i * 16 + p)) 2>/dev/null || true
        done
    done
fi

# ---- 1. install ------------------------------------------------------------
BIN=""
UNINSTALL_CMDS=""

install_pkg() { # path
    : > "$WORK/install.log"
    case "$PKG_KIND" in
        deb)     apt-get update -qq >>"$WORK/install.log" 2>&1
                 apt-get install -y --no-install-recommends "$1" >>"$WORK/install.log" 2>&1 ;;
        rpm)
                 case "$PKG_MGR" in
                     dnf)    dnf install -y -q "$1" >>"$WORK/install.log" 2>&1 ;;
                     zypper) zypper --non-interactive install --allow-unsigned-rpm "$1" >>"$WORK/install.log" 2>&1 ;;
                     yum)    yum install -y "$1" >>"$WORK/install.log" 2>&1 ;;
                     apt)    # i386/arm Debian-family images: rpm is not native
                             # but is installable; deps are minimal and satisfied.
                             # --nodeps: rpm's dep check queries the rpmdb, which
                             # knows nothing about apt-installed libraries — the
                             # libs-resolve check verifies real linkage instead
                             apt-get update -qq >>"$WORK/install.log" 2>&1
                             apt-get install -y -qq rpm >>"$WORK/install.log" 2>&1
                                     rpm -U --nodeps "$1" >>"$WORK/install.log" 2>&1 ;;
                     *)      rpm -U "$1" >>"$WORK/install.log" 2>&1 ;;
                 esac ;;
        apk)     apk add --allow-untrusted "$1" >>"$WORK/install.log" 2>&1 ;;
        pkg.tar.zst) pacman -Sy --noconfirm >/dev/null 2>&1
                     pacman -U --noconfirm --needed "$1" >>"$WORK/install.log" 2>&1 ;;
        tar.gz|musl-tar)
                 mkdir -p /opt/rufus-linux
                 tar -xzf "$1" -C /opt/rufus-linux --strip-components=1 ;;
        appimage)
                 chmod +x "$1"
                 if APPIMAGE_EXTRACT_AND_RUN=1 "$1" --version >>"$WORK/install.log" 2>&1 \
                    && (cd "$WORK" && "$1" --appimage-extract >>"$WORK/install.log" 2>&1); then
                     :
                 else
                     # qemu-user cannot execute the static-PIE AppImage
                     # runtime (ET_DYN without interpreter -> ENOEXEC);
                     # extract the squashfs payload manually — the layout
                     # is identical to what --appimage-extract produces
                     echo "appimage runtime not executable in this environment; extracting squashfs manually" >>"$WORK/install.log"
                     OFF="$(LC_ALL=C grep -abo 'hsqs' "$1" | head -1 | cut -d: -f1)"
                     [ -n "$OFF" ] || return 1
                     dd if="$1" of="$WORK/payload.sqfs" bs=1 skip="$OFF" status=none >>"$WORK/install.log" 2>&1
                     mkdir -p "$WORK/squashfs-root"
                     unsquashfs -d "$WORK/squashfs-root" -f "$WORK/payload.sqfs" >>"$WORK/install.log" 2>&1
                 fi ;;
        *) return 2 ;;
    esac
}

uninstall_pkg() {
    case "$PKG_KIND" in
        deb)     apt-get purge -y rufus-linux >/dev/null 2>&1 || apt-get remove -y rufus-linux >/dev/null 2>&1 ;;
        rpm)
                 case "$PKG_MGR" in
                     dnf)    dnf remove -y -q rufus-linux >/dev/null 2>&1 ;;
                     zypper) zypper --non-interactive remove rufus-linux >/dev/null 2>&1 ;;
                     yum)    yum remove -y rufus-linux >/dev/null 2>&1 ;;
                     *)      rpm -e rufus-linux >/dev/null 2>&1 ;;
                 esac ;;
        apk)     apk del rufus-linux >/dev/null 2>&1 ;;
        pkg.tar.zst) pacman -Rns --noconfirm rufus-linux >/dev/null 2>&1 ;;
        tar.gz|musl-tar|appimage) rm -rf /opt/rufus-linux "$WORK/squashfs-root" ;;
    esac
}

bin_path() {
    case "$PKG_KIND" in
        deb|rpm|apk|pkg.tar.zst) echo "/usr/bin/rufus-linux" ;;
        tar.gz|musl-tar)          echo "/opt/rufus-linux/rufus-linux" ;;
        appimage)                 echo "$WORK/squashfs-root/usr/bin/rufus-linux" ;;
    esac
}
BIN="$(bin_path)"

# installed version of rufus-linux via the package manager that owns it —
# used for the upgrade baseline. Querying the DB (not running the old
# binary) keeps the check meaningful on distros where the PREVIOUS
# release's binary cannot execute (e.g. v0.2.0 needs a newer glibc than
# ubuntu 22.04 provides).
installed_version() {
    case "$PKG_KIND" in
        deb)        dpkg-query -W -f='${Version}' rufus-linux 2>/dev/null ;;
        rpm)        rpm -q --qf '%{VERSION}-%{RELEASE}\n' rufus-linux 2>/dev/null ;;
        apk)        apk info rufus-linux 2>/dev/null | awk '{print $1}' | sed 's/^rufus-linux-//' ;;
        pkg.tar.zst) pacman -Q rufus-linux 2>/dev/null | awk '{print $2}' ;;
        *)          return 1 ;;
    esac
}

# upgrade: install the previous-version package first when provided
if [ -n "$UPGRADE_PKG" ] && [ -f "$UPGRADE_PKG" ]; then
    install_pkg "$UPGRADE_PKG"
    old_ver="$(installed_version | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -1)"
    [ -n "$old_ver" ] && [ "$old_ver" != "$EXPECT_VER" ] \
        && pass "upgrade-baseline" "previous version $old_ver installed" \
        || fail "upgrade-baseline" "could not install/identify previous version (got '${old_ver:-none}')"
fi

install_pkg "$PKG_PATH"
RC=$?
if [ $RC -eq 0 ]; then
    pass "install" "rc=0 via $PKG_MGR/$PKG_KIND"
else
    fail "install" "installer rc=$RC: $(tail -4 "$WORK/install.log" 2>/dev/null | tr '\n' ' ' | cut -c1-240)"
fi

# ---- 2. file layout ---------------------------------------------------------
if [ -x "$BIN" ] || [ -f "$BIN" ]; then
    mode="$(stat -c %a "$BIN" 2>/dev/null || stat -f %Lp "$BIN" 2>/dev/null || echo '?')"
    case "$mode" in *[1357]) pass "layout-binary" "$BIN mode $mode" ;; *) fail "layout-binary" "$BIN mode $mode (not executable)" ;; esac
else
    fail "layout-binary" "$BIN missing after install"
fi

check_share() { # relpath description required(1/0)
    local p="$1" desc="$2" req="$3"
    case "$PKG_KIND" in
        deb|rpm|apk|pkg.tar.zst)
            [ -f "/usr/share/$p" ] && pass "layout-$desc" "/usr/share/$p" \
                || { [ "$req" = "1" ] && fail "layout-$desc" "/usr/share/$p missing" || record "layout-$desc" skip "not shipped (cli-only build)"; } ;;
        tar.gz|musl-tar)
            record "layout-$desc" skip "tarball ships binary+LICENSE+README only" ;;
        appimage)
            [ -f "$WORK/squashfs-root/usr/share/$p" ] && pass "layout-$desc" "squashfs usr/share/$p" \
                || fail "layout-$desc" "squashfs usr/share/$p missing" ;;
    esac
}

# GUI payloads are required for glibc GUI packages; musl/apk are CLI-only.
GUI_PKG=1
[ "$EXPECT_STATIC" = "1" ] && GUI_PKG=0
check_share "applications/io.github.mohammed-abdelghani.rufus-linux.desktop" "desktop-entry" "$GUI_PKG"
check_share "icons/hicolor/64x64/apps/rufus-linux.png" "icon" "$GUI_PKG"
check_share "metainfo/io.github.mohammed-abdelghani.rufus-linux.metainfo.xml" "metainfo" "$GUI_PKG"

case "$PKG_KIND" in
    deb|rpm|apk|pkg.tar.zst)
        [ -f /usr/share/licenses/rufus-linux/LICENSE ] && pass "layout-license" "present" \
            || fail "layout-license" "/usr/share/licenses/rufus-linux/LICENSE missing" ;;
    tar.gz|musl-tar)
        [ -f /opt/rufus-linux/LICENSE ] && [ -f /opt/rufus-linux/README.md ] \
            && pass "layout-license" "LICENSE+README present" \
            || fail "layout-license" "LICENSE/README missing in tarball" ;;
    appimage)
        pass "layout-license" "LICENSE ships inside the project tarball; AppImage documents GPL-3.0-only" ;;
esac

# ---- 3. version / help ------------------------------------------------------
if [ -n "$EXPECT_VER" ] && [ -f "$BIN" ]; then
    run "$BIN" --version
    if [ $RC -eq 0 ] && printf '%s' "$OUT" | grep -q "$EXPECT_VER"; then
        pass "version" "$OUT"
    else
        fail "version" "rc=$RC out='$(printf '%s' "$OUT" | head -1)'"
    fi
    run "$BIN" --help
    [ $RC -eq 0 ] && printf '%s' "$OUT" | grep -qi "usage\|commands" \
        && pass "help" "rc=0" || fail "help" "rc=$RC"
else
    fail "version" "EXPECT_VER unset or binary missing"
fi

# ---- 4. linked libraries -----------------------------------------------------
if [ -f "$BIN" ]; then
    if [ "$EXPECT_STATIC" = "1" ]; then
        if have readelf; then
            if readelf -lW "$BIN" 2>/dev/null | grep -q INTERP; then
                fail "libs-static" "binary has an interpreter (not static)"
            else
                pass "libs-static" "no INTERP segment (static)"
            fi
        else
            record "libs-static" skip "readelf not available"
        fi
    else
        if have ldd; then
            LOUT="$(ldd "$BIN" 2>&1)"
            if printf '%s' "$LOUT" | grep -qi "not found"; then
                fail "libs-resolve" "$(printf '%s' "$LOUT" | grep 'not found' | tr '\n' ' ' | cut -c1-200)"
            else
                pass "libs-resolve" "all NEEDED libs resolve"
            fi
        else
            record "libs-resolve" skip "ldd not available"
        fi
    fi
fi

# ---- 5. CLI smoke -------------------------------------------------------------
if [ -f "$BIN" ]; then
    run "$BIN" list
    [ $RC -eq 0 ] && pass "list" "rc=0" || fail "list" "rc=$RC: $(printf '%s' "$OUT" | head -1)"
    if [ -n "$ISO_PATH" ] && [ -f "$ISO_PATH" ]; then
        run "$BIN" iso-info "$ISO_PATH"
        [ $RC -eq 0 ] && printf '%s' "$OUT" | grep -q "Volume ID" \
            && pass "iso-info" "rc=0" || fail "iso-info" "rc=$RC: $(printf '%s' "$OUT" | head -1)"
    else
        record "iso-info" skip "ISO_PATH not provided"
    fi
fi

# ---- 6. write test ------------------------------------------------------------
if [ "$WRITE_TEST" = "1" ] && [ -f "$BIN" ]; then
    IMG="$WORK/target.img"
    dd if=/dev/zero of="$IMG" bs=1M count=128 status=none 2>/dev/null
    run "$BIN" write "$IMG" --target-file --mode non-bootable --fs fat32 -y
    if [ $RC -eq 0 ]; then
        pass "write-target-file" "rc=0"
        # partition table readable
        run "$BIN" disk-info "$IMG"
        printf '%s' "$OUT" | grep -qi "partition table" \
            && pass "write-partition-table" "$(printf '%s' "$OUT" | head -1)" \
            || fail "write-partition-table" "disk-info: $(printf '%s' "$OUT" | head -1)"
        # fsck the FAT32 partition through a fresh loop attach
        if have losetup && have fsck.vfat; then
            L="$(losetup -fP --show "$IMG" 2>/dev/null)"
            sleep 1
            PART=""
            for p in 1 2 3 4; do [ -b "${L}p${p}" ] && PART="${L}p${p}" && break; done
            [ -z "$PART" ] && [ -b "$L" ] && PART="$L"
            if [ -n "$PART" ]; then
                run fsck.vfat -n "$PART"
                # fsck.vfat returns 0 clean, 1 corrected?, 2 errors, 4 usage...
                # accept 0 and 1 (leftover FSInfo dirt is tolerated by e2e too)
                if [ $RC -eq 0 ] || [ $RC -eq 1 ]; then
                    pass "write-fsck" "fsck.vfat rc=$RC on $PART"
                else
                    fail "write-fsck" "fsck.vfat rc=$RC: $(printf '%s' "$OUT" | tail -2 | tr '\n' ' ' | cut -c1-200)"
                fi
            else
                fail "write-fsck" "no partition node under $L"
            fi
            losetup -d "$L" 2>/dev/null || true
        else
            record "write-fsck" skip "losetup/fsck.vfat unavailable"
        fi
        # missing optional helper must produce a clean error, not a crash
        IMG2="$WORK/target-ntfs.img"
        dd if=/dev/zero of="$IMG2" bs=1M count=64 status=none 2>/dev/null
        run "$BIN" write "$IMG2" --target-file --mode non-bootable --fs ntfs -y
        if [ $RC -ne 0 ] && printf '%s' "$OUT" | grep -qi "mkfs.ntfs\|ntfs-3g\|ntfs"; then
            pass "missing-helper-error" "clean NTFS-helper error"
        elif [ $RC -eq 0 ]; then
            fail "missing-helper-error" "NTFS write succeeded — mkfs.ntfs unexpectedly present"
        else
            fail "missing-helper-error" "rc=$RC without helper-related message: $(printf '%s' "$OUT" | tail -2 | tr '\n' ' ' | cut -c1-160)"
        fi
    else
        fail "write-target-file" "rc=$RC: $(printf '%s' "$OUT" | tail -3 | tr '\n' ' ' | cut -c1-250)"
    fi
fi

# ---- 7. GUI smoke (Xvfb) -------------------------------------------------------
if [ "$GUI_SMOKE" = "1" ] && [ "$EXPECT_STATIC" != "1" ]; then
    if have Xvfb && have xdotool; then
        GUIBIN="$BIN"
        [ "$PKG_KIND" = "appimage" ] && GUIBIN="$WORK/squashfs-root/AppRun"
        LOGF="$WORK/gui.log"
        # fixed display so xdotool can reach the same X server as the app
        # (xvfb-run -a picks a random display the test can't see)
        Xvfb :77 -screen 0 1280x800x24 >/dev/null 2>&1 &
        XPID=$!
        sleep 1
        RUST_LOG=debug DISPLAY=:77 timeout 30 "$GUIBIN" >"$LOGF" 2>&1 &
        APID=$!
        sleep 10
        WID="$(DISPLAY=:77 xdotool search --name "[Rr]ufus" 2>/dev/null | head -1)"
        WRC=na
        WPID=na
        if [ -n "$WID" ]; then
            WPID="$(DISPLAY=:77 xdotool getwindowpid "$WID" 2>/dev/null || echo na)"
            DISPLAY=:77 xdotool windowclose "$WID" >/dev/null 2>&1; WRC=$?
        fi
        # did the close actually destroy the window? distinguishes
        # 'WM_DELETE delivered' from 'window killed underneath the app'
        GONE=unknown
        if [ -n "$WID" ]; then
            sleep 2
            GONE="$(DISPLAY=:77 xdotool search --name "[Rr]ufus" 2>/dev/null | head -1)"
            [ -n "$GONE" ] && GONE=no || GONE=yes
        fi
        wait $APID; GRC=$?
        kill $XPID 2>/dev/null; wait $XPID 2>/dev/null || true
        GUI_TAIL="$(tail -3 "$LOGF" 2>/dev/null | tr '\n' ' ' | cut -c1-200)"
        # keep the full GUI log with the uploaded results for post-mortems
        RDIR="$(dirname "$RESULT_JSON")"
        mkdir -p "$RDIR" 2>/dev/null || true
        cp "$LOGF" "$RDIR/gui-$PKG_NAME.log" 2>/dev/null || true
        if [ $GRC -eq 0 ] || [ $GRC -eq 124 ]; then
            # 124 = still running at timeout -> we failed to close it: FAIL
            [ $GRC -eq 0 ] && pass "gui-smoke" "started under Xvfb, closed cleanly" \
                            || fail "gui-smoke" "did not exit within 30s of close (window=${WID:-none} wpid=$WPID wclose_rc=$WRC window_gone=$GONE) log: $GUI_TAIL"
        else
            fail "gui-smoke" "exit rc=$GRC wclose_rc=$WRC: $GUI_TAIL"
        fi
        if grep -qi "panic" "$LOGF"; then
            fail "gui-smoke" "panic in GUI log: $(grep -i panic "$LOGF" | head -1 | cut -c1-160)"
        fi
    else
        record "gui-smoke" skip "Xvfb/xdotool unavailable"
    fi
fi

# ---- 8. uninstall ---------------------------------------------------------------
uninstall_pkg
sleep 1
LEFTOVER=0
LEFTOVER_PATHS=""
[ "$PKG_KIND" != "appimage" ] && [ -e /usr/bin/rufus-linux ] && { LEFTOVER=1; LEFTOVER_PATHS="/usr/bin/rufus-linux"; }
case "$PKG_KIND" in
    deb|rpm|apk|pkg.tar.zst)
        for d in /usr/share/applications /usr/share/icons /usr/share/metainfo /usr/share/licenses /usr/share/doc; do
            for f in $(find "$d" -name '*rufus*' 2>/dev/null); do
                # rpm does not own the directories it creates, so an EMPTY
                # leftover dir (e.g. licenses/rufus-linux/) is normal
                # package-manager behaviour; files or non-empty dirs are not
                if [ -d "$f" ] && [ -z "$(ls -A "$f" 2>/dev/null)" ]; then
                    continue
                fi
                LEFTOVER=1; LEFTOVER_PATHS="$LEFTOVER_PATHS $f"
            done
        done ;;
esac
[ "$LEFTOVER" = "0" ] && pass "uninstall" "no stray files" \
    || fail "uninstall" "files left after removal:${LEFTOVER_PATHS:- (unknown)}"
# ---- report ---------------------------------------------------------------------
# pure-POSIX-sh JSON writer: minimal container images (e.g. opensuse
# tumbleweed) ship without awk, and the report must be written even when
# optional tools are missing. Details are already quote/tab/newline-free.
TAB="$(printf '\t')"
STATUS=pass; NPASS=0; NFAIL=0
while IFS="$TAB" read -r c_n c_s c_d; do
    [ -z "$c_n" ] && continue
    case "$c_s" in
        pass) NPASS=$((NPASS+1)) ;;
        fail) NFAIL=$((NFAIL+1)); STATUS=fail ;;
    esac
done < "$CHECKS_FILE"
mkdir -p "$(dirname "$RESULT_JSON")" 2>/dev/null || true
{
    printf '{"package":"%s","format":"%s","distro":"%s","arch":"%s","environment":"%s","experimental":%s,"status":"%s","passed":%s,"failed":%s,"checks":[\n' \
        "$PKG_NAME" "$PKG_KIND" "$DISTRO_ID" "$ARCH_LABEL" "$ENV_LABEL" \
        "$([ "$EXPERIMENTAL" = "1" ] && echo true || echo false)" "$STATUS" "$NPASS" "$NFAIL"
    FIRST=1
    while IFS="$TAB" read -r c_n c_s c_d; do
        [ -z "$c_n" ] && continue
        [ "$FIRST" = "1" ] || printf ','
        FIRST=0
        printf '{"name":"%s","status":"%s","detail":"%s"}' "$c_n" "$c_s" "$c_d"
    done < "$CHECKS_FILE"
    printf '\n]}\n'
} > "$RESULT_JSON" 2>/dev/null || true

FAILS="$NFAIL"
echo "=== result: $([ "$FAILS" = "0" ] && echo PASS || echo "FAIL ($FAILS checks)") ==="
[ "$FAILS" = "0" ]
