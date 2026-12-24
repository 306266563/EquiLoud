#!/system/bin/sh
# EquiLoud - configuration control (Magisk / KernelSU / APatch, root shell)
#
# Usage:
#   equiloud-ctl.sh status
#   equiloud-ctl.sh mode speaker|iso|headphone
#   equiloud-ctl.sh strength 0..100
#   equiloud-ctl.sh reset
#
# Channel: persist.equiloud.mode / persist.equiloud.strength first. Both are
# written and read back; if that fails, any partial properties are cleared and
# a root-owned, audioserver-readable file is written instead. The engine polls
# only in non-realtime commands: INIT, SET_CONFIG, ENABLE, SET_VOLUME and
# SET_DEVICE. Nothing realtime is touched here.

P_MODE=persist.equiloud.mode
P_STR=persist.equiloud.strength
CONF_DIRS="/data/misc/audioserver /data/misc/audio"
LOG=/data/local/tmp/equiloud_fx.log

usage() {
  cat <<'EOF'
EquiLoud control (root)

  equiloud-ctl.sh status
      Show configured profile, channel, invalid marker and the last profile
      reported by the running effect.

  equiloud-ctl.sh mode speaker|iso|headphone
      Keep the current strength and change the profile.

  equiloud-ctl.sh strength 0..100
      Keep the current profile and change the intensity (0 = bypass).

  equiloud-ctl.sh reset
      Set mode=speaker strength=100.

The effect reads the configuration on the next INIT / SET_CONFIG / ENABLE /
SET_VOLUME / SET_DEVICE. Use the module Action button or `status` to see the
last profile the effect actually logged. Prefix reads with `su -c` if needed.
EOF
}

die_usage() {
  echo "equiloud-ctl: $*" >&2
  echo "Usage: equiloud-ctl.sh status | mode speaker|iso|headphone | strength 0..100 | reset" >&2
  exit 2
}

valid_mode() {
  case "$1" in speaker|iso|headphone) return 0;; *) return 1;; esac
}

# Normalise an integer 0..100. Rejects signs, decimals, blanks and huge values.
norm_strength() {
  case "$1" in ''|*[!0-9]*) return 1;; esac
  [ "${#1}" -le 6 ] || return 1
  [ "$1" -ge 0 ] 2>/dev/null && [ "$1" -le 100 ] 2>/dev/null || return 1
  _n=$(printf '%s' "$1" | sed 's/^0*//')
  [ -n "$_n" ] || _n=0
  printf '%s' "$_n"
}

trim() {
  printf '%s' "$1" | tr -d '\r' | sed 's/^[[:space:]]*//; s/[[:space:]]*$//'
}

prop_get() {
  getprop "$1" 2>/dev/null | tr -d '\r\n'
}

props_empty() {
  [ -z "$(prop_get "$P_MODE")" ] && [ -z "$(prop_get "$P_STR")" ]
}

props_match() {
  [ "$(prop_get "$P_MODE")" = "$1" ] && [ "$(prop_get "$P_STR")" = "$2" ]
}

# Echo each usable resetprop path once (Magisk, APatch, KernelSU layouts).
resetprop_tools() {
  _seen=":"
  for _t in \
    "$(command -v resetprop 2>/dev/null)" \
    /data/adb/ap/bin/resetprop \
    /data/adb/magisk/resetprop \
    /data/adb/ksu/bin/resetprop \
    /data/adb/modules/equiloud/bin/resetprop; do
    [ -n "$_t" ] && [ -x "$_t" ] || continue
    case "$_seen" in *":$_t:"*) continue;; esac
    _seen="$_seen$_t:"
    printf '%s\n' "$_t"
  done
}

# Try the official property service first, then resetprop. Every attempt is
# verified through getprop; true means both values are live and readable.
write_props() {
  _wm=$1
  _ws=$2
  if command -v setprop >/dev/null 2>&1; then
    setprop "$P_MODE" "$_wm" 2>/dev/null
    setprop "$P_STR" "$_ws" 2>/dev/null
    props_match "$_wm" "$_ws" && return 0
  fi
  _tools=$(resetprop_tools)
  [ -n "$_tools" ] || return 1
  _oldifs=$IFS
  IFS='
'
  for _tool in $_tools; do
    IFS=$_oldifs
    # A direct-persistent variant first, then runtime-only.
    "$_tool" -n -p "$P_MODE" "$_wm" >/dev/null 2>&1
    "$_tool" -n -p "$P_STR" "$_ws" >/dev/null 2>&1
    if props_match "$_wm" "$_ws"; then
      return 0
    fi
    "$_tool" -n "$P_MODE" "$_wm" >/dev/null 2>&1
    "$_tool" -n "$P_STR" "$_ws" >/dev/null 2>&1
    if props_match "$_wm" "$_ws"; then
      # Best effort: also update the persistent store when -p is supported.
      "$_tool" -p "$P_MODE" "$_wm" >/dev/null 2>&1
      "$_tool" -p "$P_STR" "$_ws" >/dev/null 2>&1
      return 0
    fi
    "$_tool" "$P_MODE" "$_wm" >/dev/null 2>&1
    "$_tool" "$P_STR" "$_ws" >/dev/null 2>&1
    if props_match "$_wm" "$_ws"; then
      return 0
    fi
  done
  IFS=$_oldifs
  return 1
}

# Remove both properties (runtime and, best effort, persistent storage). Used
# before the file fallback so a stale or half-written property cannot shadow it.
clear_props() {
  if command -v setprop >/dev/null 2>&1; then
    setprop "$P_MODE" "" 2>/dev/null
    setprop "$P_STR" "" 2>/dev/null
    props_empty && return 0
  fi
  _tools=$(resetprop_tools)
  [ -n "$_tools" ] || return 1
  _oldifs=$IFS
  IFS='
'
  for _tool in $_tools; do
    IFS=$_oldifs
    "$_tool" -n -d "$P_MODE" >/dev/null 2>&1
    "$_tool" -n -d "$P_STR" >/dev/null 2>&1
    if props_empty; then
      "$_tool" -p -d "$P_MODE" >/dev/null 2>&1
      "$_tool" -p -d "$P_STR" >/dev/null 2>&1
      return 0
    fi
    "$_tool" -n "$P_MODE" "" >/dev/null 2>&1
    "$_tool" -n "$P_STR" "" >/dev/null 2>&1
    if props_empty; then
      "$_tool" -p -d "$P_MODE" >/dev/null 2>&1
      "$_tool" -p -d "$P_STR" >/dev/null 2>&1
      return 0
    fi
  done
  IFS=$_oldifs
  return 1
}

# Populate CFG_MODE, CFG_STRENGTH, CFG_SOURCE, CFG_INVALID, CFG_PROBLEM using
# the same precedence as config.rs: non-empty property pair, first readable
# file, then defaults. Any malformed source falls back to speaker/100 as one.
read_config() {
  CFG_MODE=speaker
  CFG_STRENGTH=100
  CFG_SOURCE=default
  CFG_INVALID=0
  CFG_PROBLEM=""

  _pm_raw=$(prop_get "$P_MODE")
  _ps_raw=$(prop_get "$P_STR")
  if [ -n "$_pm_raw" ] || [ -n "$_ps_raw" ]; then
    CFG_SOURCE=prop
    if [ -n "$_pm_raw" ]; then _pm=$(trim "$_pm_raw"); else _pm=speaker; fi
    if [ -n "$_ps_raw" ]; then _ps=$(trim "$_ps_raw"); else _ps=100; fi
    _bad=0
    if ! valid_mode "$_pm"; then
      _bad=1
      CFG_PROBLEM="bad mode value"
    fi
    _norm=$(norm_strength "$_ps" 2>/dev/null) || _bad=1
    if [ "$_bad" -eq 0 ]; then
      CFG_MODE=$_pm
      CFG_STRENGTH=$_norm
      return 0
    fi
    [ -n "$CFG_PROBLEM" ] || CFG_PROBLEM="bad strength value"
    CFG_INVALID=1
    return 0
  fi

  _oldifs=$IFS
  IFS='
'
  for _dir in $CONF_DIRS; do
    IFS=$_oldifs
    _f="$_dir/equiloud.conf"
    if [ ! -e "$_f" ]; then continue; fi
    if [ ! -r "$_f" ]; then
      CFG_SOURCE=denied
      CFG_PROBLEM="configuration file exists but is unreadable"
      return 0
    fi
    CFG_SOURCE=file
    _m=speaker
    _s=100
    _bad=0
    _line_no=0
    while IFS= read -r _raw || [ -n "$_raw" ]; do
      _line_no=$((_line_no + 1))
      _line=$(trim "$_raw")
      [ -n "$_line" ] || continue
      case "$_line" in
        \#*) continue;;
        mode=*)
          _v=$(trim "${_line#mode=}")
          if valid_mode "$_v"; then _m=$_v; else _bad=1; CFG_PROBLEM="line $_line_no bad mode"; break; fi
          ;;
        strength=*)
          _v=$(trim "${_line#strength=}")
          _norm=$(norm_strength "$_v" 2>/dev/null) || { _bad=1; CFG_PROBLEM="line $_line_no bad strength"; break; }
          _s=$_norm
          ;;
        *=*)
          _bad=1
          CFG_PROBLEM="line $_line_no unknown key"
          break
          ;;
        *)
          _bad=1
          CFG_PROBLEM="line $_line_no is not key=value"
          break
          ;;
      esac
    done < "$_f"
    IFS=$_oldifs
    if [ "$_bad" -eq 0 ]; then
      CFG_MODE=$_m
      CFG_STRENGTH=$_s
    else
      CFG_INVALID=1
    fi
    return 0
  done
  IFS=$_oldifs
  return 0
}

pick_conf_path() {
  _oldifs=$IFS
  IFS='
'
  for _dir in $CONF_DIRS; do
    IFS=$_oldifs
    if [ -d "$_dir" ]; then
      printf '%s' "$_dir/equiloud.conf"
      return 0
    fi
  done
  IFS=$_oldifs
  # Last resort on a device that has neither directory yet.
  if mkdir -p /data/misc/audio 2>/dev/null; then
    chmod 0700 /data/misc/audio 2>/dev/null
    chown audioserver:audioserver /data/misc/audio 2>/dev/null
    printf '%s' "/data/misc/audio/equiloud.conf"
    return 0
  fi
  return 1
}

label_conf() {
  _path=$1
  command -v chcon >/dev/null 2>&1 && chcon u:object_r:audioserver_data_file:s0 "$_path" 2>/dev/null
  if command -v ls >/dev/null 2>&1; then
    ls -Z "$_path" 2>/dev/null | grep -q 'audioserver_data_file' && return 0
  fi
  command -v restorecon >/dev/null 2>&1 && restorecon -F "$_path" >/dev/null 2>&1
  ls -Z "$_path" 2>/dev/null | grep -q 'audioserver_data_file' && return 0
  return 1
}

# Write a complete pair via a labelled temporary file in the same directory,
# then rename. A failure leaves the old file untouched unless the rename
# already happened (the old file is replaced only by a readable valid pair).
write_conf_file() {
  _fm=$1
  _fs=$2
  _path=$(pick_conf_path) || return 1
  _dir=${_path%/*}
  _tmp="$_path.tmp.$$"
  (umask 022; printf 'mode=%s\nstrength=%s\n' "$_fm" "$_fs" > "$_tmp") 2>/dev/null || {
    rm -f "$_tmp" 2>/dev/null
    return 1
  }
  chown 0:0 "$_tmp" 2>/dev/null
  chmod 0644 "$_tmp" 2>/dev/null
  if ! label_conf "$_tmp"; then
    rm -f "$_tmp" 2>/dev/null
    echo "equiloud-ctl: warning: could not label $_path as audioserver_data_file" >&2
  fi
  mv -f "$_tmp" "$_path" 2>/dev/null || {
    rm -f "$_tmp" 2>/dev/null
    return 1
  }
  sync 2>/dev/null
  return 0
}

read_live() {
  _l=""
  if [ -f "$LOG" ]; then
    _l=$(grep ' mode=' "$LOG" 2>/dev/null | tail -n 1)
  fi
  if [ -z "$_l" ]; then
    _l=$(logcat -d -s EquiLoud:I 2>/dev/null | grep ' mode=' | tail -n 1 | sed 's/^.*EquiLoud[^:]*: *//')
  fi
  printf '%s' "$_l"
}

field() {
  printf '%s\n' "$2" | sed -n "s/.* $1=\\([^ ]*\\).*/\\1/p" | head -n 1
}

show_status() {
  read_config
  _inv=""
  [ "$CFG_INVALID" -eq 1 ] && _inv=" (invalid config -> fallback speaker/100${CFG_PROBLEM:+: $CFG_PROBLEM})"
  printf 'configured  mode=%s strength=%s source=%s%s\n' "$CFG_MODE" "$CFG_STRENGTH" "$CFG_SOURCE" "$_inv"
  printf 'properties  %s=%s %s=%s\n' "$P_MODE" "$(prop_get "$P_MODE")" "$P_STR" "$(prop_get "$P_STR")"
  _shown=0
  _oldifs=$IFS
  IFS='
'
  for _dir in $CONF_DIRS; do
    IFS=$_oldifs
    _f="$_dir/equiloud.conf"
    if [ -e "$_f" ]; then
      printf 'file        %s %s\n' "$_f" "$(ls -lZ "$_f" 2>/dev/null)"
      _shown=1
      break
    fi
  done
  IFS=$_oldifs
  [ "$_shown" -eq 1 ] || printf 'file        none of the candidate paths exists\n'
  _live=$(read_live)
  if [ -z "$_live" ]; then
    printf 'engine      no data yet (no engine log line with mode=)\n'
    return 0
  fi
  _lm=$(field mode "$_live")
  _ls=$(field strength "$_live")
  _lc=$(field source "$_live")
  _le=""
  case "$_live" in *invalid=1*) _le=" invalid=1 (invalid config, fallback speaker/100)";; esac
  if [ -n "$_lm" ] && [ -n "$_ls" ]; then
    printf 'engine      mode=%s strength=%s source=%s%s [last engine log]\n' "$_lm" "$_ls" "${_lc:-?}" "$_le"
  else
    printf 'engine      log line has no profile fields: %s\n' "$_live"
  fi
  return 0
}

apply() {
  _am=$1
  _as=$2
  _channel=""
  if write_props "$_am" "$_as"; then
    _channel=prop
  else
    if ! clear_props; then
      echo "equiloud-ctl: could not clear partial properties; nothing written to file" >&2
      return 1
    fi
    if write_conf_file "$_am" "$_as"; then
      _channel=file:$(pick_conf_path)
    else
      echo "equiloud-ctl: property and file channels both failed" >&2
      return 1
    fi
  fi

  read_config
  if [ "$CFG_INVALID" -eq 1 ] || [ "$CFG_MODE" != "$_am" ] || [ "$CFG_STRENGTH" != "$_as" ]; then
    echo "equiloud-ctl: readback mismatch: wanted mode=$_am strength=$_as, got mode=$CFG_MODE strength=$CFG_STRENGTH source=$CFG_SOURCE invalid=$CFG_INVALID" >&2
    return 1
  fi
  printf 'OK mode=%s strength=%s channel=%s\n' "$CFG_MODE" "$CFG_STRENGTH" "$_channel"
  echo "The running effect applies it on the next INIT / SET_CONFIG / ENABLE / SET_VOLUME / SET_DEVICE."
  echo "Check with: equiloud-ctl.sh status  (or the module Action button)"
  return 0
}

CMD=${1:-}
case "$CMD" in
  status)
    [ "$#" -eq 1 ] || die_usage "status takes no arguments"
    show_status
    ;;
  mode)
    [ "$#" -eq 2 ] || die_usage "mode needs exactly one of: speaker, iso, headphone"
    valid_mode "$2" || die_usage "invalid mode '$2' (expected speaker, iso or headphone)"
    read_config
    apply "$2" "$CFG_STRENGTH"
    ;;
  strength)
    [ "$#" -eq 2 ] || die_usage "strength needs exactly one integer from 0 to 100"
    _new=$(norm_strength "$2") || die_usage "invalid strength '$2' (expected integer 0..100)"
    read_config
    apply "$CFG_MODE" "$_new"
    ;;
  reset)
    [ "$#" -eq 1 ] || die_usage "reset takes no arguments"
    apply speaker 100
    ;;
  help|-h|--help)
    usage
    ;;
  "")
    die_usage "missing command"
    ;;
  *)
    die_usage "unknown command '$CMD'"
    ;;
esac
