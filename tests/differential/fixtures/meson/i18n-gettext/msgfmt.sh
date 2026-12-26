#!/bin/sh
[ "$1" = -o ] || exit 1
output=$2 input=$3
shift 3
{ echo "options: $*"; cat "$input"; } > "$output"
