# Installs Tessarum on Windows (x64), or brings it up to date. In PowerShell:
#
#   irm https://raw.githubusercontent.com/OleksiiShcherbyna/tessarum/main/install.ps1 | iex
#
# Windows asks about programs that a browser marked as downloaded. This way there is no such mark;
# no protection is switched off and no administrator is needed. The file is checked against the
# checksums of the release. macOS and Linux have install.sh.
#
# $env:TESSARUM_DIR   where to put it (%LOCALAPPDATA%\Programs\Tessarum)
# $env:TESSARUM_TAG   a release other than the latest, such as v0.6.0

# In a block of its own: nothing of it stays in the window, and a script cut off on its way does
# not run at all.
& {
    $ErrorActionPreference = 'Stop'
    # The progress bar makes a download many times slower in Windows PowerShell.
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol =
        [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    if (-not [Environment]::Is64BitOperatingSystem) {
        throw 'Tessarum was not installed: it needs a 64-bit Windows.'
    }
    $repo = 'https://github.com/OleksiiShcherbyna/tessarum/releases'
    $from = "$repo/latest/download"
    if ($env:TESSARUM_TAG) { $from = "$repo/download/$env:TESSARUM_TAG" }
    $dir = $env:TESSARUM_DIR
    if (-not $dir) { $dir = Join-Path $env:LOCALAPPDATA 'Programs\Tessarum' }

    $work = Join-Path ([IO.Path]::GetTempPath()) ('tessarum-' + [Guid]::NewGuid())
    New-Item -ItemType Directory -Force $work | Out-Null
    try {
        $sums = Join-Path $work 'sums.txt'
        Invoke-WebRequest "$from/SHA256SUMS.txt" -OutFile $sums -UseBasicParsing
        $line = Get-Content $sums |
            Where-Object { $_ -match '^([0-9a-f]{64}) [ *](Tessarum-[0-9.]+-windows-x86_64\.zip)$' } |
            Select-Object -First 1
        if (-not $line) { throw 'Tessarum was not installed: the release has no file for Windows.' }
        $want, $file = $line -split ' [ *]', 2

        Write-Host "Downloading $file"
        $zip = Join-Path $work 'file.zip'
        Invoke-WebRequest "$from/$file" -OutFile $zip -UseBasicParsing
        if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $want) {
            throw 'Tessarum was not installed: the file is damaged or is not the one that was released.'
        }
        Expand-Archive $zip -DestinationPath $work -Force

        New-Item -ItemType Directory -Force $dir | Out-Null
        $exe = Join-Path $dir 'tessarum.exe'
        $new = "$exe.new"
        $old = "$exe.old"
        Copy-Item (Join-Path $work 'tessarum.exe') $new -Force
        # A running program cannot be overwritten, but it can be renamed. Tessarum itself removes
        # the old one when it starts.
        Remove-Item $old -Force -ErrorAction SilentlyContinue
        if (Test-Path $exe) {
            if (Test-Path $old) {
                Remove-Item $new -Force
                throw 'Tessarum was not installed: quit Tessarum first, then run the line again.'
            }
            Move-Item $exe $old
        }
        try {
            Move-Item $new $exe
        } catch {
            if (Test-Path $old) { Move-Item $old $exe }
            throw
        }
        Remove-Item $old -Force -ErrorAction SilentlyContinue

        $menu = [Environment]::GetFolderPath('Programs')
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $menu 'Tessarum.lnk'))
        $link.TargetPath = $exe
        $link.WorkingDirectory = $env:USERPROFILE
        $link.Save()

        Write-Host "Installed: $exe, and in the Start menu"
        Write-Host 'If Tessarum is open, quit it and open it again to have this version.'
    } finally {
        Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
    }
}
