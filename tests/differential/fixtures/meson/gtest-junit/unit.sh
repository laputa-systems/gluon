#!/bin/sh
for arg in "$@"; do
  case "$arg" in
    --gtest_output=xml:*) file=${arg#--gtest_output=xml:} ;;
  esac
done
cat > "$file" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<testsuites tests="3" failures="1" errors="0">
<testsuite name="Math" tests="2" failures="1" errors="0" skipped="0" time="0.01">
<testcase name="Adds" classname="Math" result="completed" timestamp="2026-01-01" file="math.cc" line="3" time="0.001"/>
<testcase name="Fails" classname="Math" time="0.002"><failure message="expected 2">detail</failure></testcase>
</testsuite>
<testsuite name="Text" tests="1" failures="0" errors="0" skipped="1" time="0.01">
<testcase name="Skips" classname="Text" time="0"><skipped/></testcase>
</testsuite>
</testsuites>
XML
exit 1
