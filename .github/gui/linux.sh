#!/usr/bin/env bash
# Starts the real program on a virtual display, types into it and checks what the shell did.
set -u
app=$1; out=$2; work=/tmp/gui
mkdir -p "$out" "$work"; fail=0
export DISPLAY=:9 SHELL=/bin/bash
Xvfb :9 -screen 0 1280x800x24 >/dev/null 2>&1 & sleep 2
openbox >/dev/null 2>&1 & sleep 2
"$app" >"$out/app.log" 2>&1 & pid=$!
sleep 12
# By process: the shell renames the window ("user@host: ~" on the runners).
if ! timeout 60 xdotool search --sync --onlyvisible --all --pid $pid --name '.' windowactivate --sync; then
  echo "FAILED: the window did not appear"; cat "$out/app.log"
  # What is there instead: whether the program still runs, and every window with a name.
  ps -o pid,stat,wchan:30,time,args -p $pid
  for w in $(timeout 5 xdotool search --name .); do timeout 5 xdotool getwindowname "$w"; done
  timeout 10 import -window root "$out/no-window.png"
  kill $pid; exit 1
fi
shot() { sleep 1; import -window root "$out/$1.png"; }
keys() { xdotool key --delay 80 "$@"; sleep 1; }
line() { xdotool type --delay 60 "$1"; xdotool key Return; sleep 2; }
check() { if [ -f "$work/$1" ]; then echo "ok: $2"; else echo "FAILED: $2"; fail=1; fi; }
line "echo 1 > $work/typed"; check typed "typing reaches the shell"; shot 1-typed
keys ctrl+shift+t; sleep 2; line "echo 1 > $work/tab"; check tab "a new tab takes input"; shot 2-tab
keys ctrl+shift+d; sleep 2; line "echo 1 > $work/split"; check split "a split pane takes input"; shot 3-split
line "sleep 60"
setxkbmap ru,us; keys ctrl+54; setxkbmap us
line "echo 1 > $work/interrupt"; check interrupt "Ctrl+C in the Russian layout"; shot 4-interrupt
printf 'echo 1 > %s/pasted' "$work" | xclip -selection clipboard -i >/dev/null 2>&1
keys ctrl+shift+v; keys Return; check pasted "paste"; shot 5-paste
keys ctrl+shift+p; shot 6-palette; keys Escape
kill -0 $pid 2>/dev/null || { echo "FAILED: the program is no longer running"; fail=1; }
keys alt+F4; sleep 4
if kill -0 $pid 2>/dev/null; then echo "FAILED: the window did not close"; fail=1; kill $pid; else echo "ok: closes"; fi
# Closed while the search for containers still runs: the window must go at once.
mkdir -p "$work/slow"; printf '#!/bin/sh\nexec sleep 30\n' >"$work/slow/kubectl"; chmod +x "$work/slow/kubectl"
PATH="$work/slow:$PATH" "$app" --fresh >>"$out/app.log" 2>&1 & pid=$!
timeout 60 xdotool search --sync --onlyvisible --pid $pid --name '.' windowactivate --sync >/dev/null
start=$(date +%s%N); xdotool key alt+F4
while kill -0 $pid 2>/dev/null && [ $(( ($(date +%s%N) - start) / 1000000 )) -lt 10000 ]; do sleep 0.02; done
ms=$(( ($(date +%s%N) - start) / 1000000 ))
if [ $ms -lt 800 ]; then echo "ok: closes at once ($ms ms)"; else echo "FAILED: closing took $ms ms"; fail=1; kill $pid 2>/dev/null; fi
if grep -q panicked "$out/app.log"; then echo "FAILED: panic"; grep -A3 panicked "$out/app.log"; fail=1; fi
exit $fail
