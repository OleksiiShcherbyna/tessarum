#!/usr/bin/env bash
# Starts the real program, types into it and checks what the shell did.
set -u
app=$1; out=$2; work=/tmp/gui
mkdir -p "$out" "$work"; fail=0
"$app" >"$out/app.log" 2>&1 & pid=$!
sleep 15
ui() { osascript -e "tell application \"System Events\" to $1" || echo "osascript refused: $1"; sleep 1; }
ui "set frontmost of (first process whose unix id is $pid) to true"
shot() { sleep 1; screencapture -x "$out/$1.png"; }
line() { ui "keystroke \"$1\""; ui "key code 36"; sleep 2; }
check() { if [ -f "$work/$1" ]; then echo "ok: $2"; else echo "FAILED: $2"; fail=1; fi; }
shot 0-start
line "echo 1 > $work/typed"; check typed "typing reaches the shell"; shot 1-typed
ui 'keystroke "t" using command down'; sleep 2; line "echo 1 > $work/tab"; check tab "a new tab takes input"; shot 2-tab
ui 'keystroke "d" using command down'; sleep 2; line "echo 1 > $work/split"; check split "a split pane takes input"; shot 3-split
line "sleep 60"
ui 'keystroke "c" using control down'; line "echo 1 > $work/interrupt"; check interrupt "Ctrl+C"; shot 4-interrupt
printf 'echo 1 > %s/pasted' "$work" | pbcopy
ui 'keystroke "v" using command down'; ui "key code 36"; sleep 2; check pasted "paste"; shot 5-paste
ui 'keystroke "p" using {command down, shift down}'; shot 6-palette; ui "key code 53"
if kill -0 $pid 2>/dev/null; then kill $pid; else echo "FAILED: the program is no longer running"; fail=1; fi
# The red button, pressed while the search for containers still runs: the program must go at once.
mkdir -p "$work/slow"; printf '#!/bin/sh\nexec sleep 30\n' >"$work/slow/kubectl"; chmod +x "$work/slow/kubectl"
PATH="$work/slow:$PATH" "$app" --fresh >>"$out/app.log" 2>&1 & pid=$!
window="window 1 of (first process whose unix id is $pid)"
for i in $(seq 100); do
  osascript -e "tell application \"System Events\" to get $window" >/dev/null 2>&1 && break; sleep 0.1
done
now() { perl -MTime::HiRes=time -e 'printf "%d", time*1000'; }
osascript -e "tell application \"System Events\" to click button 1 of $window" >/dev/null || echo "osascript refused the click"
start=$(now)
while kill -0 $pid 2>/dev/null && [ $(( $(now) - start )) -lt 10000 ]; do sleep 0.02; done
ms=$(( $(now) - start ))
if [ $ms -lt 800 ]; then echo "ok: closes at once ($ms ms)"; else echo "FAILED: closing took $ms ms"; fail=1; kill $pid 2>/dev/null; fi
if grep -q panicked "$out/app.log"; then echo "FAILED: panic"; grep -A3 panicked "$out/app.log"; fail=1; fi
exit $fail
