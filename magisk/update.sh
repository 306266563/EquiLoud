#!/system/bin/sh
# EquiLoud - cloud update
#
# usage:
#   update.sh check          rate limited: pulls update.json at most once per
#                            UPDATE_GAP seconds
#   update.sh check force    ignore the rate limit and report progress (used
#                            by action.sh, the module Action button)
#
# update.json lives at the repository root. It is the same file the managers
# read through module.prop's updateJson when the user taps "check for
# updates". When its versionCode is newer than this module's, the zip named by
# zipUrl is downloaded, checked for a zip signature and installed through the
# manager that is running this script:
#
#   Magisk     magisk --install-module ZIP
#   KernelSU   ksud module install ZIP
#   APatch     apd module install ZIP   (also has "run action for module ID")
#
# The new files land in the manager's module directory (or modules_update) and
# take effect after a reboot.

MODDIR=${0%/*}
LOG=/data/local/tmp/equiloud.log
UPDATE_URL=https://raw.githubusercontent.com/306266563/EquiLoud/main/update.json
STATE=/data/adb/equiloud
STAMP=$STATE/update.stamp
DL=$STATE/dl
UPDATE_GAP=86400

stamp_write() {
  mkdir -p "$STATE" 2>/dev/null
  date +%s > "$STAMP" 2>/dev/null
}

stamp_recent() {
  [ -f "$STAMP" ] || return 1
  last=$(cat "$STAMP" 2>/dev/null)
  case "$last" in ''|*[!0-9]*) return 1 ;; esac
  now=$(date +%s)
  [ $((now - last)) -lt "$UPDATE_GAP" ]
}

pick_fetch() {
  FETCH_KIND=""
  FETCH_BIN=""
  for c in /system/bin/curl /system/xbin/curl /data/adb/ksu/bin/curl /data/adb/ap/bin/curl; do
    if [ -x "$c" ]; then FETCH_KIND=curl; FETCH_BIN="$c"; return 0; fi
  done
  for c in /system/bin/wget /system/xbin/wget; do
    if [ -x "$c" ]; then FETCH_KIND=wget; FETCH_BIN="$c"; return 0; fi
  done
  for c in /data/adb/ksu/bin/busybox /data/adb/ap/bin/busybox /data/adb/magisk/busybox; do
    if [ -x "$c" ]; then FETCH_KIND=busybox; FETCH_BIN="$c"; return 0; fi
  done
  return 1
}

# get_url URL -> stdout
get_url() {
  case "$FETCH_KIND" in
    curl)    "$FETCH_BIN" -fsSL --max-time 20 "$1" 2>/dev/null ;;
    wget)    "$FETCH_BIN" -q -O - "$1" 2>/dev/null ;;
    busybox) "$FETCH_BIN" wget -q -O - "$1" 2>/dev/null ;;
  esac
}

# dl_url URL OUT
dl_url() {
  case "$FETCH_KIND" in
    curl)    "$FETCH_BIN" -fsSL --max-time 120 -o "$2" "$1" 2>/dev/null ;;
    wget)    "$FETCH_BIN" -q -O "$2" "$1" 2>/dev/null ;;
    busybox) "$FETCH_BIN" wget -q -O "$2" "$1" 2>/dev/null ;;
  esac
}

install_zip() {
  zip=$1

  if [ -n "$KSU" ] || [ -d /data/adb/ksu ]; then
    for k in /data/adb/ksu/bin/ksud /data/adb/ksud; do
      [ -x "$k" ] || continue
      out=$("$k" module install "$zip" 2>&1)
      rc=$?
      [ "$rc" -eq 0 ] || echo "ksud: $out"
      return "$rc"
    done
    echo "update: ksud not found"
    return 1
  fi

  if [ -n "$APATCH" ] || [ -d /data/adb/ap ]; then
    for a in /data/adb/ap/bin/apd /data/adb/apd; do
      [ -x "$a" ] || continue
    out=$("$a" module install "$zip" 2>&1)
    rc=$?
    [ "$rc" -eq 0 ] || echo "apd: $out"
    return "$rc"
    done
    echo "update: apd not found"
    return 1
  fi

  for m in /data/adb/magisk/magisk64 /data/adb/magisk/magisk32 /system/bin/magisk /debug_ramdisk/magisk; do
    [ -x "$m" ] || continue
    out=$("$m" --install-module "$zip" 2>&1)
    rc=$?
    [ "$rc" -eq 0 ] || echo "magisk: $out"
    return "$rc"
  done

  echo "update: no manager CLI found (magisk / ksud / apd)"
  return 1
}

check_update() {
  force=$1

  if [ -z "$force" ] && stamp_recent; then
    return 0
  fi

  pick_fetch || { echo "update: no curl or wget available"; return 1; }

  raw=$(get_url "$UPDATE_URL")
  [ -n "$raw" ] || { echo "update: cannot fetch update.json"; return 1; }

  remote_ver=$(printf '%s\n' "$raw" | sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)
  remote_code=$(printf '%s\n' "$raw" | sed -n 's/.*"versionCode"[[:space:]]*:[[:space:]]*\([0-9][0-9]*\).*/\1/p' | head -n 1)
  remote_zip=$(printf '%s\n' "$raw" | sed -n 's/.*"zipUrl"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)

  if [ -z "$remote_code" ] || [ -z "$remote_zip" ]; then
    echo "update: update.json has no versionCode or zipUrl"
    return 1
  fi

  local_ver=$(sed -n 's/^version=//p' "$MODDIR/module.prop" | head -n 1)
  local_code=$(sed -n 's/^versionCode=//p' "$MODDIR/module.prop" | head -n 1)
  case "$local_code" in ''|*[!0-9]*) local_code=0 ;; esac

  if [ "$remote_code" -le "$local_code" ]; then
    echo "update: up to date ($local_ver)"
    stamp_write
    return 0
  fi

  echo "update: $local_ver ($local_code) -> $remote_ver ($remote_code)"
  mkdir -p "$DL" || { echo "update: cannot create $DL"; return 1; }
  pkg="$DL/EquiLoud-$remote_ver.zip"
  rm -f "$pkg"
  dl_url "$remote_zip" "$pkg" || { echo "update: download failed"; return 1; }

  sig=$(head -c 2 "$pkg" 2>/dev/null)
  size=$(wc -c < "$pkg" 2>/dev/null | tr -d ' ')
  if [ "$sig" != "PK" ] || [ -z "$size" ] || [ "$size" -lt 1024 ]; then
    echo "update: download is not a zip (sig=$sig size=$size)"
    rm -f "$pkg"
    return 1
  fi
  echo "update: downloaded $(basename "$pkg") ($size bytes)"

  if install_zip "$pkg"; then
    echo "update: installed $remote_ver, reboot to apply"
    stamp_write
    return 0
  fi

  echo "update: install failed, zip kept at $pkg"
  return 1
}

case "$1" in
  check) check_update "$2" ;;
  *) echo "usage: $0 check [force]"; exit 2 ;;
esac
