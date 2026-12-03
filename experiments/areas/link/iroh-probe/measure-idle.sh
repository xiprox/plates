#!/bin/sh
# Holds one link open for 5 minutes, sending a line every 2s, and prints each side's CPU time and
# resident memory at 30s and at 5 minutes. Run from this folder after `cargo build --release`.
B=target/release/iroh-probe
mkdir -p target/keys
$B serve --key target/keys/idle-serve.key > target/idle-serve.log 2>&1 &
SERVE=$!
sleep 3
ID=$(grep -o 'bound [0-9a-f]*' target/idle-serve.log | cut -d' ' -f2)
$B dial "$ID" --key target/keys/idle-dial.key --seconds 330 > target/idle-dial.log 2>&1 &
DIAL=$!
sleep 30
echo "at 30s:"; ps -o pid,time,rss,command -p $SERVE,$DIAL | sed 's/--key.*//'
sleep 270
echo "at 300s:"; ps -o pid,time,rss,command -p $SERVE,$DIAL | sed 's/--key.*//'
wait $DIAL
kill $SERVE
grep -c . target/idle-dial.log | sed 's/^/dial log lines: /'
