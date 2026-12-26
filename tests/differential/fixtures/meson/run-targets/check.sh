#!/bin/sh
# Checks what a run target was started with.
set -e
kind=$1; shift
case $kind in
  arguments)
    test -f "$1" && test "${1##*/}" = 'two words' && test -x "$2" && test -f "$3" && test $# = 3
    test "$EXTRA" = 'a b' && test -z "$MESON_SUBDIR" && test -n "$MESONINTROSPECT"
    test -f "$MESON_SOURCE_ROOT/check.sh" && test "$MESON_BUILD_ROOT" = "$PWD"
    ls "$PWD" | grep -q '^liblibs\.[ds]' ;;
  nested)
    test "$MESON_SUBDIR" = sub && test -f "$1/meson.build" ;;
  built)
    cd "$1"; test -f stamp.txt && test ! -f liblibs.a && test -f subprojects/child/child.txt ;;
  *)
    exit 1 ;;
esac
