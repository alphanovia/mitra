#!/bin/bash
# compare real vs built mitra check on every .mitra (not stores) under given dirs
REAL=/home/claude/mitra/target/release/mitra; BUILT=/home/claude/sb/target/release/mitra
same=0; diffc=0; total=0
for f in $(find "$@" -name '*.mitra' ! -name evidence.mitra ! -name '*.store.mitra' | sort); do
  d=$(dirname $f); b=$(basename $f)
  r=$(cd $d && timeout 60 $REAL check $b 2>&1); re=$?
  o=$(cd $d && timeout 60 $BUILT check $b 2>&1); oe=$?
  rc=$(echo "$r" | grep -oE '^(error|warning|finding)\[[A-Z][0-9]{3}\]' | grep -oE '[A-Z][0-9]{3}' | sort -u | tr '\n' ' ')
  oc=$(echo "$o" | grep -oE '[A-Z][0-9]{3}' | sort -u | tr '\n' ' ')
  rce=$(echo "$r" | grep -oE '^error\[[A-Z][0-9]{3}\]' | grep -oE '[A-Z][0-9]{3}' | sort -u | tr '\n' ' ')
  total=$((total+1))
  if [ $re = $oe ]; then same=$((same+1)); else diffc=$((diffc+1)); fi
  printf "%s\treal=%s [%s]\tbuilt=%s [%s]\t%s\n" "$f" $re "$rce" $oe "$oc" "$(echo "$o" | grep -m1 -E '^error' | cut -c1-110)"
done
echo "TOTAL $total same-exit $same differ $diffc"
