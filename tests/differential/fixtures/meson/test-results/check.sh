#!/bin/sh
echo "script got $*"
test -f "$1" && test -x "$2"
