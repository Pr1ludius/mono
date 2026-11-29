# Runs Mono-Windows-Setup.exe with its window, clicks through it and saves a picture of each
# page, so a person can look at the installer without a Windows PC at hand. Best effort:
# it never fails (exit code 0 whatever happens) and says in notes.txt what it couldn't do.
#
#   powershell -ExecutionPolicy Bypass -File packaging\windows\check\screenshots.ps1 -Setup out\Mono-Windows-Setup.exe -Out shots
#
# Pictures (in -Out): welcome, installing, after-install (the whole screen: Mono should be
# open), mono-running (the message when Mono is open), options, complete, uninstall-confirm,
# uninstall-complete. Each window twice: <name>.png cut from the screen, the way a person
# sees it, and <name>-window.png drawn by the window itself (PrintWindow), which also works
# when something covers it but may show a plain title bar.
#
# It installs Mono for the current user, starts and stops it, and uninstalls it again. Run by
# .github/workflows/installer-check.yml after check-install.ps1; the texts it looks for are
# the English ones.
param(
  [Parameter(Mandatory = $true)][string]$Setup,
  [Parameter(Mandatory = $true)][string]$Out
)
$ErrorActionPreference = 'Continue'

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class MonoWin {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr dlg, int id);
  [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetLastActivePopup(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);

  public static string Text(IntPtr h) { StringBuilder s = new StringBuilder(512); GetWindowTextW(h, s, 512); return s.ToString(); }
  public static string Class(IntPtr h) { StringBuilder s = new StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }

  // The first visible top-level dialog whose title starts with `title`.
  public static IntPtr Top(string title) {
    IntPtr found = IntPtr.Zero;
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      if (IsWindowVisible(h) && Class(h) == "#32770" && Text(h).StartsWith(title, StringComparison.Ordinal)) { found = h; return false; }
      return true;
    }, IntPtr.Zero);
    return found;
  }

  // The first visible button (a link and a check box are buttons too) inside `parent` whose
  // text, without the "&" of its shortcut letter, starts with `text`.
  public static IntPtr Button(IntPtr parent, string text) {
    IntPtr found = IntPtr.Zero;
    EnumChildWindows(parent, delegate(IntPtr h, IntPtr l) {
      if (IsWindowVisible(h) && string.Equals(Class(h), "Button", StringComparison.OrdinalIgnoreCase)
          && Text(h).Replace("&", "").StartsWith(text, StringComparison.OrdinalIgnoreCase)) { found = h; return false; }
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
'@

[void][MonoWin]::SetProcessDPIAware()
$WM_CLOSE = 0x0010; $WM_COMMAND = 0x0111; $BM_SETCHECK = 0x00F1
$Setup = (Resolve-Path $Setup).Path
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$notes = Join-Path $Out 'notes.txt'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Mono'

function Note([string]$text) {
  Write-Output $text
  Add-Content -LiteralPath $notes -Value $text
}

# Wait (at most $seconds) for a visible dialog whose title starts with $title.
function Wait-Window([string]$title, [int]$seconds = 30) {
  for ($i = 0; $i -lt $seconds * 5; $i++) {
    $h = [MonoWin]::Top($title)
    if ($h -ne [IntPtr]::Zero) { return $h }
    Start-Sleep -Milliseconds 200
  }
  return [IntPtr]::Zero
}

function Save-Bitmap($bmp, [string]$name) {
  $bmp.Save((Join-Path $Out "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
}

# The whole screen.
function Shot-Screen([string]$name) {
  try {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
    $g.Dispose()
    Save-Bitmap $bmp $name
    Note "saved $name.png (the whole screen)"
  } catch { Note "no picture $name.png: $_" }
}

# One window: from the screen, and drawn by the window itself.
function Shot([IntPtr]$h, [string]$name) {
  try {
    [void][MonoWin]::SetForegroundWindow($h)
    Start-Sleep -Milliseconds 400
    $r = New-Object MonoWin+RECT
    if (-not [MonoWin]::GetWindowRect($h, [ref]$r)) { Note "no picture $name.png: the window has no place on the screen"; return }
    $w = $r.Right - $r.Left; $hh = $r.Bottom - $r.Top
    if ($w -le 0 -or $hh -le 0) { Note "no picture $name.png: the window is empty"; return }
    try {
      $bmp = New-Object System.Drawing.Bitmap $w, $hh
      $g = [System.Drawing.Graphics]::FromImage($bmp)
      $g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
      $g.Dispose()
      Save-Bitmap $bmp $name
      Note "saved $name.png"
    } catch { Note "no picture $name.png (from the screen): $_" }
    $bmp = New-Object System.Drawing.Bitmap $w, $hh
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $g.GetHdc()
    $ok = [MonoWin]::PrintWindow($h, $hdc, 2)   # 2: with what the compositor draws
    $g.ReleaseHdc($hdc)
    $g.Dispose()
    if ($ok) { Save-Bitmap $bmp "$name-window"; Note "saved $name-window.png" } else { $bmp.Dispose(); Note "no picture $name-window.png: PrintWindow refused" }
  } catch { Note "no picture of $name`: $_" }
}

# Click the wizard's own buttons: 1 is Next / Install / Close, 2 is Cancel.
function Click-Id([IntPtr]$window, [int]$id) {
  [void][MonoWin]::PostMessageW($window, $WM_COMMAND, [IntPtr]$id, [MonoWin]::GetDlgItem($window, $id))
}

# Click a button or a link inside a page (the page is the control's parent).
function Click-Control([IntPtr]$control) {
  $id = [MonoWin]::GetDlgCtrlID($control)
  [void][MonoWin]::PostMessageW([MonoWin]::GetParent($control), $WM_COMMAND, [IntPtr]$id, $control)
}

# Wait until the button 1 (Close, once the work is done) can be clicked, or the window is gone.
function Wait-Done([IntPtr]$window, [int]$seconds = 300) {
  for ($i = 0; $i -lt $seconds * 5; $i++) {
    if (-not [MonoWin]::IsWindow($window)) { return $false }
    if ([MonoWin]::IsWindowEnabled([MonoWin]::GetDlgItem($window, 1))) { return $true }
    Start-Sleep -Milliseconds 200
  }
  return $false
}

function Wait-Gone([IntPtr]$window, [int]$seconds = 300) {
  for ($i = 0; $i -lt $seconds * 5 -and [MonoWin]::IsWindow($window); $i++) { Start-Sleep -Milliseconds 200 }
  return (-not [MonoWin]::IsWindow($window))
}

function Stop-Mono {
  Get-Process -Name Mono -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
}

try {
  Set-Content -LiteralPath $notes -Value "Pictures of $Setup, taken $(Get-Date -Format u)"
  Stop-Mono

  # 1. The usual way: one screen, Install, and Mono opens.
  Note ''
  Note '1. Welcome, Install'
  Start-Process -FilePath $Setup | Out-Null
  $w = Wait-Window 'Mono Setup'
  if ($w -eq [IntPtr]::Zero) {
    Note 'PROBLEM: the installer window did not appear within 30 seconds.'
  } else {
    Start-Sleep -Seconds 1
    Shot $w 'welcome'
    Note "the main button says: $([MonoWin]::Text([MonoWin]::GetDlgItem($w, 1)))"
    Click-Id $w 1
    Start-Sleep -Milliseconds 350
    if ([MonoWin]::IsWindow($w)) { Shot $w 'installing' }
    if (Wait-Gone $w 300) { Note 'the installer closed by itself after installing' } else { Note 'PROBLEM: the installer is still open 5 minutes after Install.'; Shot $w 'stuck' }
    Start-Sleep -Seconds 6
    if (Get-Process -Name Mono -ErrorAction SilentlyContinue) { Note 'Mono is running after the installer closed' } else { Note 'PROBLEM: Mono is not running after the installer closed.' }
    Shot-Screen 'after-install'
  }

  # 2. Again while Mono is open: the message, then Options and the page after an install
  #    that doesn't open Mono.
  Note ''
  Note '2. Installing over a running Mono, Options'
  # If Mono didn't start above, hold the event it would hold (src/win.rs).
  $held = $null
  if (-not (Get-Process -Name Mono -ErrorAction SilentlyContinue)) {
    $held = New-Object System.Threading.EventWaitHandle($false, [System.Threading.EventResetMode]::AutoReset, 'Local\Mono.Calendar.ShowWindow')
  }
  Start-Process -FilePath $Setup | Out-Null
  $w = Wait-Window 'Mono Setup'
  if ($w -eq [IntPtr]::Zero) {
    Note 'PROBLEM: the installer window did not appear within 30 seconds.'
  } else {
    Start-Sleep -Seconds 1
    Click-Id $w 1
    Start-Sleep -Seconds 2
    $box = [MonoWin]::GetLastActivePopup($w)
    if ($box -ne $w -and $box -ne [IntPtr]::Zero) {
      Shot $box 'mono-running'
      Click-Id $box 2   # Cancel: back to the Welcome page
      Start-Sleep -Seconds 1
    } else {
      Note 'PROBLEM: no "Mono is running" message after Install.'
    }
    if ($held) { $held.Dispose() }
    Stop-Mono
    if (-not [MonoWin]::IsWindow($w)) {
      Note 'PROBLEM: the installer closed after Cancel on the message; it should stay on its first page.'
    } else {
      $link = [MonoWin]::Button($w, 'Options')
      if ($link -eq [IntPtr]::Zero) {
        Note 'PROBLEM: no Options link on the Welcome page.'
      } else {
        Click-Control $link
        Start-Sleep -Seconds 1
        Shot $w 'options'
        $desktop = [MonoWin]::Button($w, 'Add a shortcut')
        $open = [MonoWin]::Button($w, 'Open Mono')
        if ($desktop -eq [IntPtr]::Zero -or $open -eq [IntPtr]::Zero) {
          Note 'PROBLEM: the Options page lacks its two check boxes.'
        } else {
          [void][MonoWin]::SendMessageW($desktop, $BM_SETCHECK, [IntPtr]1, [IntPtr]::Zero)
          [void][MonoWin]::SendMessageW($open, $BM_SETCHECK, [IntPtr]0, [IntPtr]::Zero)
        }
      }
      Click-Id $w 1
      Start-Sleep -Milliseconds 500
      if (Wait-Done $w 300) {
        Start-Sleep -Milliseconds 500
        Shot $w 'complete'
        Note "the main button says: $([MonoWin]::Text([MonoWin]::GetDlgItem($w, 1)))"
        Click-Id $w 1
        [void](Wait-Gone $w 20)
      } else {
        Note 'PROBLEM: the installer did not stay on its last page (Open Mono was switched off).'
      }
      $desktopLink = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Mono.lnk'
      if (Test-Path -LiteralPath $desktopLink) { Note 'the desktop shortcut is there, as asked' } else { Note 'PROBLEM: no desktop shortcut although the box was ticked.' }
      if (Get-Process -Name Mono -ErrorAction SilentlyContinue) { Note 'PROBLEM: Mono was started although the box was cleared.' } else { Note 'Mono was not started, as asked' }
    }
  }
  Stop-Mono

  # 3. The uninstaller.
  Note ''
  Note '3. Uninstall'
  $un = Join-Path $dir 'Uninstall Mono.exe'
  if (-not (Test-Path -LiteralPath $un)) {
    Note "PROBLEM: no uninstaller in $dir."
  } else {
    Start-Process -FilePath $un | Out-Null
    $w = Wait-Window 'Mono Uninstall'
    if ($w -eq [IntPtr]::Zero) {
      Note 'PROBLEM: the uninstaller window did not appear within 30 seconds.'
    } else {
      Start-Sleep -Seconds 1
      Shot $w 'uninstall-confirm'
      Click-Id $w 1
      Start-Sleep -Milliseconds 500
      if (Wait-Done $w 120) {
        Start-Sleep -Milliseconds 500
        Shot $w 'uninstall-complete'
        Click-Id $w 1
        [void](Wait-Gone $w 20)
      } else {
        Note 'PROBLEM: the uninstaller did not reach its last page.'
      }
    }
    Start-Sleep -Seconds 3
    if (Test-Path -LiteralPath $dir) { Note "PROBLEM: $dir is still there after uninstalling." } else { Note "$dir is gone" }
  }
} catch {
  Note "PROBLEM: the script stopped: $_"
} finally {
  # Leave nothing open or installed behind.
  try {
    foreach ($title in 'Mono Setup', 'Mono Uninstall') {
      $w = [MonoWin]::Top($title)
      if ($w -ne [IntPtr]::Zero) { [void][MonoWin]::PostMessageW($w, $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero) }
    }
    Stop-Mono
    $un = Join-Path $dir 'Uninstall Mono.exe'
    if (Test-Path -LiteralPath $un) { Start-Process -FilePath $un -ArgumentList '/S' -Wait }
  } catch { }
}
exit 0
