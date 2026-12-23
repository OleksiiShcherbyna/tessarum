# Starts the real program, types into it and checks what the shell did.
param($app, $out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$work = 'C:\gui'
New-Item -ItemType Directory -Force $out, $work | Out-Null
$script:fail = 0
# 2 is the window subsystem: with 3 a console window opens beside the program.
$bytes = [System.IO.File]::ReadAllBytes($app)
$pe = [System.BitConverter]::ToInt32($bytes, 0x3c)
if ([System.BitConverter]::ToUInt16($bytes, $pe + 0x5c) -eq 2) { 'ok: no console window' }
else { 'FAILED: built as a console program'; $script:fail = 1 }
$version = & $app --version | Out-String
if ($version -match 'Tessarum') { 'ok: --version prints' } else { 'FAILED: --version prints nothing'; $script:fail = 1 }
$p = Start-Process $app -PassThru -RedirectStandardError "$out\app.log"
$shell = New-Object -ComObject WScript.Shell
Start-Sleep 15
$null = $shell.AppActivate($p.Id)
Start-Sleep 2
function Shot($name) {
    Start-Sleep 1
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $img = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($img)
    $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $img.Save("$out\$name.png"); $g.Dispose(); $img.Dispose()
}
function Keys($k) { [System.Windows.Forms.SendKeys]::SendWait($k); Start-Sleep 1 }
function Line($text) { Keys $text; Keys '{ENTER}'; Start-Sleep 2 }
function Check($file, $what) {
    if (Test-Path "$work\$file") { "ok: $what" } else { "FAILED: $what"; $script:fail = 1 }
}
Line "echo 1 > $work\typed";   Check typed 'typing reaches the shell'; Shot 1-typed
Keys '^+t'; Start-Sleep 3; Line "echo 1 > $work\tab";   Check tab 'a new tab takes input'; Shot 2-tab
Keys '^+d'; Start-Sleep 3; Line "echo 1 > $work\split"; Check split 'a split pane takes input'; Shot 3-split
Line 'ping -n 60 127.0.0.1'
$null = $shell.AppActivate($p.Id); Start-Sleep 2
Keys '^c'; Start-Sleep 3; Line "echo 1 > $work\interrupt"; Check interrupt 'Ctrl+C'; Shot 4-interrupt
Set-Clipboard "echo 1 > $work\pasted"
Keys '^+v'; Keys '{ENTER}'; Start-Sleep 2; Check pasted 'paste'; Shot 5-paste
Keys '^+p'; Shot 6-palette; Keys '{ESC}'
if ($p.HasExited) { 'FAILED: the program is no longer running'; $script:fail = 1 }
Keys '%{F4}'; Start-Sleep 4
if ($p.HasExited) { 'ok: closes' } else { 'FAILED: the window did not close'; $script:fail = 1; $p.Kill() }
# Closed as soon as the window is there, while the start's background work may still run.
$p = Start-Process $app -ArgumentList '--fresh' -PassThru
for ($i = 0; $i -lt 200 -and $p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 50; $p.Refresh() }
# A moment for the window to start listening; a close sent before that is lost.
Start-Sleep -Milliseconds 700; $p.Refresh()
"window $($p.MainWindowHandle) '$($p.MainWindowTitle)'"
$watch = [System.Diagnostics.Stopwatch]::StartNew()
"close sent: $($p.CloseMainWindow())"
$gone = $p.WaitForExit(10000)
$ms = $watch.ElapsedMilliseconds
if ($gone -and $ms -lt 1500) { "ok: closes at once ($ms ms)" } else { "FAILED: closing took $ms ms"; $script:fail = 1; if (-not $gone) { $p.Kill() } }
if (Select-String -Path "$out\app.log" -Pattern 'panicked' -Quiet) { 'FAILED: panic'; Get-Content "$out\app.log"; $script:fail = 1 }
exit $script:fail
