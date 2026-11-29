# Installs Mono-Windows-Setup.exe without a window, checks what it leaves on the computer,
# uninstalls it and checks that nothing stays behind. Then the same with a folder of its own
# choosing (/D=), with a "running Mono" in the way. Exit code 1 if any check fails.
#
#   pwsh packaging\windows\check\check-install.ps1 -Setup out\Mono-Windows-Setup.exe -Stage stage\Mono -Version 0.1.0
#
# -Stage is the folder the installer was built from (Mono.exe, LICENSE.txt, NOTICE.txt,
# ambient\*.m4a). Run by .github/workflows/installer-check.yml; works on any Windows 10/11
# where Mono isn't installed (it installs and removes Mono for the current user).
param(
  [Parameter(Mandatory = $true)][string]$Setup,
  [Parameter(Mandatory = $true)][string]$Stage,
  [string]$Version = ''
)
$ErrorActionPreference = 'Stop'

$Setup = (Resolve-Path $Setup).Path
$Stage = (Resolve-Path $Stage).Path
$default = Join-Path $env:LOCALAPPDATA 'Programs\Mono'
$startLink = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Mono.lnk'
$desktopLink = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Mono.lnk'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Mono'
$appIdKey = 'HKCU:\Software\Classes\AppUserModelId\Mono.Calendar'
# The event a running Mono holds (src/win.rs); the installer waits while it exists.
$runningEvent = 'Local\Mono.Calendar.ShowWindow'

$script:failed = @()
function Check([string]$what, $ok) {
  if ($ok) { Write-Output "ok    $what" } else { Write-Output "FAIL  $what"; $script:failed += $what }
}

# Start a program, wait for it (at most $seconds) and give its exit code; -1 if it didn't end.
function Run([string]$file, [string[]]$arguments, [int]$seconds = 300) {
  $p = Start-Process -FilePath $file -ArgumentList $arguments -PassThru
  $null = $p.Handle   # keeps the exit code readable after the process is gone
  if (-not $p.WaitForExit($seconds * 1000)) {
    try { $p.Kill() } catch { }
    return -1
  }
  return $p.ExitCode
}

function Reg([string]$name) {
  try { return (Get-ItemProperty -Path $key -Name $name -ErrorAction Stop).$name } catch { return $null }
}

function Check-Installed([string]$dir) {
  foreach ($f in 'Mono.exe', 'LICENSE.txt', 'NOTICE.txt', 'Uninstall Mono.exe') {
    Check "$f is in $dir" (Test-Path -LiteralPath (Join-Path $dir $f) -PathType Leaf)
  }
  $staged = @(Get-ChildItem -LiteralPath (Join-Path $Stage 'ambient') -Filter *.m4a)
  $there = @(Get-ChildItem -LiteralPath (Join-Path $dir 'ambient') -Filter *.m4a -ErrorAction SilentlyContinue)
  Check "all $($staged.Count) focus sounds are in $dir\ambient" ($staged.Count -gt 0 -and $there.Count -eq $staged.Count)
  $same = $false
  if (Test-Path -LiteralPath (Join-Path $dir 'Mono.exe')) {
    $same = (Get-FileHash -LiteralPath (Join-Path $dir 'Mono.exe')).Hash -eq (Get-FileHash -LiteralPath (Join-Path $Stage 'Mono.exe')).Hash
  }
  Check 'the installed Mono.exe is the one that was packed' $same

  Check 'Start menu shortcut' (Test-Path -LiteralPath $startLink)
  if (Test-Path -LiteralPath $startLink) {
    $target = (New-Object -ComObject WScript.Shell).CreateShortcut($startLink).TargetPath
    Check "the shortcut starts $dir\Mono.exe (it says: $target)" ($target -eq (Join-Path $dir 'Mono.exe'))
  }
  Check 'no desktop shortcut unless asked for' (-not (Test-Path -LiteralPath $desktopLink))

  Check 'Settings > Apps: DisplayName is Mono' ((Reg 'DisplayName') -eq 'Mono')
  if ($Version) { Check "Settings > Apps: DisplayVersion is $Version (it says: $(Reg 'DisplayVersion'))" ((Reg 'DisplayVersion') -eq $Version) }
  Check "Settings > Apps: InstallLocation is $dir (it says: $(Reg 'InstallLocation'))" ((Reg 'InstallLocation') -eq $dir)
  Check 'Settings > Apps: DisplayIcon is Mono.exe' ((Reg 'DisplayIcon') -eq "$dir\Mono.exe,0")
  Check 'Settings > Apps: UninstallString' ((Reg 'UninstallString') -eq "`"$dir\Uninstall Mono.exe`"")
  Check 'Settings > Apps: QuietUninstallString' ((Reg 'QuietUninstallString') -eq "`"$dir\Uninstall Mono.exe`" /S")
  Check 'Settings > Apps: a size' ([int](Reg 'EstimatedSize') -gt 0)
  Check 'Settings > Apps: no Modify, no Repair' ((Reg 'NoModify') -eq 1 -and (Reg 'NoRepair') -eq 1)
  Check 'a silent install does not start Mono' ($null -eq (Get-Process -Name Mono -ErrorAction SilentlyContinue))
}

function Uninstall-And-Check([string]$dir) {
  $un = Join-Path $dir 'Uninstall Mono.exe'
  if (-not (Test-Path -LiteralPath $un)) { Check "there is an uninstaller in $dir" $false; return }
  # The uninstaller copies itself to the temp folder and goes on from there, so its exit
  # doesn't mean it is done: wait for the folder to go.
  $code = Run $un @('/S') 120
  for ($i = 0; $i -lt 120 -and (Test-Path -LiteralPath $dir); $i++) { Start-Sleep -Milliseconds 500 }
  Check "uninstaller: exit code 0 (it gave $code)" ($code -eq 0)
  Check "uninstaller: $dir is gone" (-not (Test-Path -LiteralPath $dir))
  Check 'uninstaller: Start menu shortcut is gone' (-not (Test-Path -LiteralPath $startLink))
  Check 'uninstaller: desktop shortcut is gone' (-not (Test-Path -LiteralPath $desktopLink))
  Check 'uninstaller: Settings > Apps entry is gone' (-not (Test-Path -LiteralPath $key))
  Check 'uninstaller: notification registration is gone' (-not (Test-Path -LiteralPath $appIdKey))
}

Write-Output "== The installer file"
$info = (Get-Item -LiteralPath $Setup).VersionInfo
Check "product name is Mono (it says: $($info.ProductName))" ($info.ProductName -eq 'Mono')
Check "description is Mono Setup (it says: $($info.FileDescription))" ($info.FileDescription -eq 'Mono Setup')
if ($Version) { Check "version is $Version (it says: $($info.ProductVersion))" ($info.ProductVersion -eq $Version) }

Write-Output "== Before"
Check 'Mono is not installed yet (this check needs a computer without it)' (-not (Test-Path -LiteralPath $default) -and -not (Test-Path -LiteralPath $key))
if ($script:failed.Count -gt 0) { Write-Output '::error::Mono is already installed here: not touching it.'; exit 1 }

Write-Output "== Silent install into the usual folder"
$code = Run $Setup @('/S')
Check "installer: exit code 0 (it gave $code)" ($code -eq 0)
Check-Installed $default

Write-Output "== Silent uninstall"
Uninstall-And-Check $default

Write-Output "== Silent install into a chosen folder (/D=), while a Mono is running"
$base = $env:RUNNER_TEMP
if (-not $base) { $base = $env:TEMP }
$custom = Join-Path $base 'MonoCheck\Mono'
if ($custom -match '\s') { $custom = 'C:\MonoCheck\Mono' }   # /D= takes no quotes; keep it free of spaces
# Hold the event a running Mono holds: the installer must wait, and go on once it is gone.
$held = New-Object System.Threading.EventWaitHandle($false, [System.Threading.EventResetMode]::AutoReset, $runningEvent)
$p = Start-Process -FilePath $Setup -ArgumentList @('/S', "/D=$custom") -PassThru
$null = $p.Handle
Start-Sleep -Seconds 5
Check 'installer waits while Mono is running' (-not $p.HasExited)
Check 'installer has written nothing while waiting' (-not (Test-Path -LiteralPath (Join-Path $custom 'Mono.exe')))
$held.Dispose()
$ended = $p.WaitForExit(300000)
if (-not $ended) { try { $p.Kill() } catch { } }
Check "installer goes on once Mono has quit: exit code 0 (it gave $($p.ExitCode))" ($ended -and $p.ExitCode -eq 0)
Check-Installed $custom

Write-Output "== Silent uninstall from the chosen folder"
Uninstall-And-Check $custom
Remove-Item -LiteralPath (Split-Path $custom) -Recurse -Force -ErrorAction SilentlyContinue

Write-Output ''
if ($script:failed.Count -gt 0) {
  foreach ($f in $script:failed) { Write-Output "::error::Installer check failed: $f" }
  exit 1
}
Write-Output 'All installer checks passed.'
