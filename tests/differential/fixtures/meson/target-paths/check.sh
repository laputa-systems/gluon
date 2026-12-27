#!/bin/sh
"$TOOL" || exit 1
for file; do
  test -f "$file" || { echo "no such file"; exit 1; }
done
