#!/usr/bin/env bash
# CLI validation tests for magisk/equiloud-ctl.sh.
#
# These run on the host without a device: every rejected form must exit 2 with
# a diagnostic BEFORE any getprop/setprop/file call, and help must document all
# four commands. Full property/file channel behavior is exercised on-device.
#
# Usage: bash test/cli_validate_test.sh
set -u

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SH="${SH:-sh}"
CTL="$ROOT/magisk/equiloud-ctl.sh"
pass=0
fail=0

expect_reject() {
  desc="$1"
  shift
  out=$("$SH" "$CTL" "$@" 2>&1)
  rc=$?
  if [ "$rc" -eq 2 ] && printf '%s\n' "$out" | grep -q '^equiloud-ctl: '; then
    pass=$((pass + 1))
    printf 'PASS reject: %s\n' "$desc"
  else
    fail=$((fail + 1))
    printf 'FAIL reject: %s (rc=%s, out=%s)\n' "$desc" "$rc" "$out"
  fi
}

expect_reject "no command" 
expect_reject "unknown command" frobnicate
expect_reject "mode without value" mode
expect_reject "mode extra argument" mode iso extra
expect_reject "mode loud" mode loud
expect_reject "mode wrong case" mode Speaker
expect_reject "mode empty" mode ""
expect_reject "strength without value" strength
expect_reject "strength 101" strength 101
expect_reject "strength 1000" strength 1000
expect_reject "strength negative" strength -1
expect_reject "strength plus sign" strength +5
expect_reject "strength decimal" strength 1.5
expect_reject "strength letters" strength abc
expect_reject "strength empty" strength ""
expect_reject "strength padded space" strength " 50"
expect_reject "strength two values" strength 40 50
expect_reject "strength overflow" strength 9999999999
expect_reject "status extra argument" status now
expect_reject "reset extra argument" reset now

out=$("$SH" "$CTL" --help 2>&1)
rc=$?
if [ "$rc" -eq 0 ] && printf '%s\n' "$out" | grep -q 'equiloud-ctl.sh status' \
   && printf '%s\n' "$out" | grep -q 'equiloud-ctl.sh mode speaker|iso|headphone' \
   && printf '%s\n' "$out" | grep -q 'equiloud-ctl.sh strength 0..100' \
   && printf '%s\n' "$out" | grep -q 'equiloud-ctl.sh reset' \
   && printf '%s\n' "$out" | grep -q 'SET_VOLUME'; then
  pass=$((pass + 1))
  printf 'PASS help lists status/mode/strength/reset and apply timing\n'
else
  fail=$((fail + 1))
  printf 'FAIL help (rc=%s)\n%s\n' "$rc" "$out"
fi

# The script must stay POSIX-sh parseable (dash on Linux, sh on Android).
if "$SH" -n "$CTL"; then
  pass=$((pass + 1))
  printf 'PASS syntax (%s -n)\n' "$SH"
else
  fail=$((fail + 1))
  printf 'FAIL syntax (%s -n)\n' "$SH"
fi

printf 'cli_validate_test: %d passed, %d failed\n' "$pass" "$fail"
[ "$fail" -eq 0 ]
