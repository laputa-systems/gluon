#!/bin/sh
# busy.sh alone|together: checks which other tests run at the same time.
case "$1" in
alone|together) ;;
*) exit ;;
esac
mkdir "running-$$"
status=0
if [ "$1" = alone ]; then
    sleep 0.2
    [ "$(ls -d running-* | wc -l)" -eq 1 ] || status=1
else
    # Leaves a marker, so that a test that has already finished counts too.
    : >"together-$MESON_TEST_ITERATION-$$"
    tries=0
    while [ "$(ls together-"$MESON_TEST_ITERATION"-* | wc -l)" -lt 2 ]; do
        tries=$((tries + 1))
        [ "$tries" -lt 50 ] || { status=1; break; }
        sleep 0.05
    done
    sleep 0.1
fi
rmdir "running-$$"
exit "$status"
