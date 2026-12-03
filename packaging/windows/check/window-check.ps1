# Round 44 — tries Mono's window on a real Windows: there is no system title bar there, the
# toolbar is one (src/desktop.rs, "Windows: the window without the system's title bar"). Best
# effort: it never fails (exit code 0 whatever happens) and writes what it saw to notes.txt,
# one "OK:" or "PROBLEM:" line per check, with a picture of the screen at each step.
#
#   powershell -ExecutionPolicy Bypass -File packaging\windows\check\window-check.ps1 -Exe stage\Mono\Mono.exe -Out wshots
#
# What it does, with the real mouse (not the page's own events):
#   1. starts Mono on a test data folder (MONO_DATA_DIR; set up, no tour, no December card);
#   2. checks the window has no system title bar (the page starts at its top);
#   3. drags it by the empty top strip, and it moves;
#   4. double-clicks there: maximized; again: back;
#   5. — ▢ ✕ in the toolbar (found by their names, English): ▢ maximizes and restores, —
#      minimizes, ✕ closes (to the tray, or Mono ends);
#   6. pulls the top edge up: the window grows.
# Run by .github/workflows/release.yml (job "Try the window", Run workflow only).
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$Out
)
$ErrorActionPreference = 'Continue'

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName WindowsBase
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class MonoWin {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int index);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr h, System.Text.StringBuilder s, int n);
  public static string Class(IntPtr h) { var s = new System.Text.StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
  public static uint Pid(IntPtr h) { uint p; GetWindowThreadProcessId(h, out p); return p; }
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  // Mono's own window: the process's biggest visible top-level window (tao also has a small
  // hidden-ish "Tao Thread Event Target" one, which .NET's MainWindowHandle may pick).
  public static IntPtr MainWindow(uint pid) {
    IntPtr best = IntPtr.Zero; long area = 0;
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      if (IsWindowVisible(h) && Pid(h) == pid && Class(h) != "Tao Thread Event Target") {
        RECT r; GetWindowRect(h, out r);
        long a = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
        if (r.Right - r.Left >= 200 && r.Bottom - r.Top >= 200 && a > area) { area = a; best = h; }
      }
      return true;
    }, IntPtr.Zero);
    return best;
  }
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
  public static void Move(int x, int y) { SetCursorPos(x, y); mouse_event(0x0001, 0, 0, 0, UIntPtr.Zero); }
  public static void Down() { mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero); }
  public static void Up() { mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero); }
}
'@ -IgnoreWarnings

[void][MonoWin]::SetProcessDPIAware()
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$notes = New-Object System.Collections.Generic.List[string]
function Note($s) { $notes.Add($s); Write-Output $s }
function Ok($s) { Note "OK: $s" }
function Problem($s) { Note "PROBLEM: $s" }
function Shot($name) {
  try {
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
    $bmp.Save((Join-Path $Out "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
  } catch { Note "(no picture $name`: $_)" }
}
# A small copy of the screen for the run's log (the workflow puts it in notices, which anyone
# can read): JPEG, 560 px wide.
function Small($name) {
  try {
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
    $w = 560; $hh = [int]($b.Height * $w / $b.Width)
    $sm = New-Object System.Drawing.Bitmap $w, $hh
    $g2 = [System.Drawing.Graphics]::FromImage($sm)
    $g2.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g2.DrawImage($bmp, 0, 0, $w, $hh)
    $enc = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object { $_.MimeType -eq 'image/jpeg' }
    $ps = New-Object System.Drawing.Imaging.EncoderParameters 1
    $ps.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter ([System.Drawing.Imaging.Encoder]::Quality), ([long]45)
    $sm.Save((Join-Path $Out "small-$name.jpg"), $enc, $ps)
    $g.Dispose(); $g2.Dispose(); $bmp.Dispose(); $sm.Dispose()
  } catch { Note "(no small picture $name`: $_)" }
}
# What is at a screen point: the window (class, process) and the page's element (UI Automation).
function What($p) {
  $w = [MonoWin]::WindowFromPoint($p)
  $s = "at $($p.X),$($p.Y): window $([MonoWin]::Class($w)) (pid $([MonoWin]::Pid($w)))"
  try {
    $e = [System.Windows.Automation.AutomationElement]::FromPoint((New-Object System.Windows.Point $p.X, $p.Y))
    $s += "; element '$($e.Current.Name)' $($e.Current.ControlType.ProgrammaticName) class '$($e.Current.ClassName)'"
  } catch { $s += "; no element ($_)" }
  $s
}
function Rect($h) { $r = New-Object MonoWin+RECT; [void][MonoWin]::GetWindowRect($h, [ref]$r); $r }
function Show($r) { "$($r.Left),$($r.Top) $($r.Right - $r.Left)x$($r.Bottom - $r.Top)" }
# The screen point of a point in the page (client area).
function At($h, $x, $y) { $p = New-Object MonoWin+POINT; $p.X = $x; $p.Y = $y; [void][MonoWin]::ClientToScreen($h, [ref]$p); $p }
function Front($h) { [void][MonoWin]::SetForegroundWindow($h); Start-Sleep -Milliseconds 300 }
# A drag with the real mouse: press, a few small moves (the page starts the system's move after
# 3 px), then on to the end, release.
function Drag($from, $dx, $dy) {
  [MonoWin]::Move($from.X, $from.Y); Start-Sleep -Milliseconds 150
  [MonoWin]::Down(); Start-Sleep -Milliseconds 120
  for ($i = 1; $i -le 4; $i++) { [MonoWin]::Move($from.X + $i * 2, $from.Y + $i); Start-Sleep -Milliseconds 60 }
  Start-Sleep -Milliseconds 400
  for ($i = 1; $i -le 10; $i++) { [MonoWin]::Move([int]($from.X + $dx * $i / 10), [int]($from.Y + $dy * $i / 10)); Start-Sleep -Milliseconds 40 }
  Start-Sleep -Milliseconds 200
  [MonoWin]::Up(); Start-Sleep -Milliseconds 700
}
function Click($p) { [MonoWin]::Move($p.X, $p.Y); Start-Sleep -Milliseconds 150; [MonoWin]::Down(); Start-Sleep -Milliseconds 60; [MonoWin]::Up(); Start-Sleep -Milliseconds 900 }
function DoubleClick($p) {
  [MonoWin]::Move($p.X, $p.Y); Start-Sleep -Milliseconds 150
  [MonoWin]::Down(); [MonoWin]::Up(); Start-Sleep -Milliseconds 90; [MonoWin]::Down(); [MonoWin]::Up()
  Start-Sleep -Milliseconds 1200
}
# A caption button by its name (aria-label), the one nearest the window's top right.
function Cap($h, $name) {
  try {
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($h)
    $cond = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::NameProperty), $name
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
    $r = Rect $h; $best = $null; $bestD = [double]::MaxValue
    foreach ($e in $all) {
      $b = $e.Current.BoundingRectangle
      if ($b.Width -le 0 -or $b.Height -le 0) { continue }
      $d = ($r.Right - ($b.Left + $b.Width / 2)) + (($b.Top + $b.Height / 2) - $r.Top)
      if ($d -lt $bestD) { $bestD = $d; $best = $b }
    }
    if ($best) { $p = New-Object MonoWin+POINT; $p.X = [int]($best.Left + $best.Width / 2); $p.Y = [int]($best.Top + $best.Height / 2); return $p }
  } catch { Note "(UI Automation: $_)" }
  return $null
}

try {
  $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
  Note "screen: $($b.Width)x$($b.Height)"

  # 1. Mono on a data folder of its own: set up already, the December card already offered.
  $data = Join-Path $env:RUNNER_TEMP 'mono-window-check'
  if (-not $env:RUNNER_TEMP) { $data = Join-Path $env:TEMP 'mono-window-check' }
  Remove-Item -Recurse -Force $data -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force -Path $data | Out-Null
  $y = (Get-Date).Year; if ((Get-Date).Month -eq 1) { $y-- }
  '{"settings":{"onboarded":true,"xmas_offered":' + $y + '}}' | Out-File -FilePath (Join-Path $data 'data.json') -Encoding ascii
  $env:MONO_DATA_DIR = $data
  $proc = Start-Process -FilePath (Resolve-Path $Exe).Path -PassThru
  $h = [IntPtr]::Zero
  for ($i = 0; $i -lt 60 -and $h -eq [IntPtr]::Zero; $i++) {
    Start-Sleep -Milliseconds 500
    $h = [MonoWin]::MainWindow([uint32]$proc.Id)
  }
  if ($h -eq [IntPtr]::Zero) { Problem 'Mono showed no window in 30 s'; Shot '0-no-window'; throw 'no window' }
  Note "window: $(Show (Rect $h)), class $([MonoWin]::Class($h))"
  # The page has loaded (and Chromium has its accessibility tree up) once its — ▢ ✕ are there.
  $t0 = Get-Date; $ready = $null
  for ($i = 0; $i -lt 60 -and -not $ready; $i++) { Start-Sleep -Seconds 1; $ready = Cap $h 'Minimize' }
  if ($ready) { Note ("the page's buttons are there after {0:N0} s" -f ((Get-Date) - $t0).TotalSeconds) } else { Problem 'the page''s buttons never showed in UI Automation (60 s)' }
  Small '0-loaded'
  # Fit it to the screen (the runner's is small): the strip at the top must be on screen.
  $fw = [Math]::Min(1180, $b.Width - 60); $fh = [Math]::Min(760, $b.Height - 60)
  [void][MonoWin]::SetWindowPos($h, [IntPtr]::Zero, 30, 30, $fw, $fh, 0x0004)
  Start-Sleep -Seconds 2
  Front $h
  [System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep -Milliseconds 600
  $r0 = Rect $h; Note "window: $(Show $r0); in front: $([MonoWin]::GetForegroundWindow() -eq $h)"
  Shot '1-open'
  Small '1-open'

  # 2. No system title bar: the page starts at the window's top. (tao keeps WS_CAPTION in the
  #    style for the shadow and snapping, so the style says nothing; where the client area
  #    begins does.)
  $c = At $h 0 0
  $gap = $c.Y - $r0.Top
  if ($gap -le 10) { Ok "no system title bar (the page starts $gap px below the window's top)" }
  else { Problem "a system title bar? the page starts $gap px below the window's top" }

  # 3. Drag by the empty strip at the top (y 8 in the page: below the 5 px resize edge, above
  #    the panels), a third of the way in.
  $w = $r0.Right - $r0.Left
  $from = At $h ([int]($w * 0.33)) 8
  Note (What $from)
  Note (What (At $h ([int]($w * 0.5)) 30))
  Drag $from 90 60
  $r1 = Rect $h; Note "after the drag: $(Show $r1)"
  if ([Math]::Abs(($r1.Left - $r0.Left) - 90) -le 12 -and [Math]::Abs(($r1.Top - $r0.Top) - 60) -le 12) { Ok 'dragging the top strip moves the window' }
  else { Problem "dragging the top strip: expected a move of 90,60, got $($r1.Left - $r0.Left),$($r1.Top - $r0.Top)" }
  Shot '2-dragged'
  Small '2-dragged'

  # 4. Double-click there: maximized; again: restored.
  Front $h
  $from = At $h ([int]($w * 0.33)) 8
  DoubleClick $from
  if ([MonoWin]::IsZoomed($h)) { Ok 'double-click on the top maximizes' } else { Problem 'double-click on the top did not maximize' }
  Shot '3-maximized'
  $from = At $h ([int](((Rect $h).Right - (Rect $h).Left) * 0.33)) 8
  DoubleClick $from
  if (-not [MonoWin]::IsZoomed($h)) { Ok 'a second double-click restores' } else { Problem 'a second double-click did not restore'; [void][MonoWin]::ShowWindow($h, 9); Start-Sleep 1 }

  # 5. The toolbar's — ▢ ✕.
  Front $h
  $max = Cap $h 'Maximize'
  if (-not $max) { Problem 'no "Maximize" button found in the page (UI Automation)' }
  else {
    Note "Maximize at $($max.X),$($max.Y)"
    Click $max
    if ([MonoWin]::IsZoomed($h)) { Ok 'the toolbar''s Maximize maximizes' } else { Problem 'the toolbar''s Maximize did nothing' }
    Shot '4-max-button'
    $res = Cap $h 'Restore Down'
    if ($res) { Click $res; if (-not [MonoWin]::IsZoomed($h)) { Ok 'Restore Down restores' } else { Problem 'Restore Down did nothing' } }
    else { Problem 'no "Restore Down" button while maximized'; [void][MonoWin]::ShowWindow($h, 9); Start-Sleep 1 }
  }
  Front $h
  $min = Cap $h 'Minimize'
  if (-not $min) { Problem 'no "Minimize" button found' }
  else {
    Click $min
    if ([MonoWin]::IsIconic($h)) { Ok 'Minimize minimizes' } else { Problem 'Minimize did nothing' }
    [void][MonoWin]::ShowWindow($h, 9); Start-Sleep -Seconds 1
  }

  # 6. The top edge resizes (y 2 in the page).
  Front $h
  $r2 = Rect $h
  $from = At $h ([int](($r2.Right - $r2.Left) / 2)) 2
  Drag $from 0 (-50)
  $r3 = Rect $h; Note "after pulling the top edge: $(Show $r3)"
  $grew = ($r3.Bottom - $r3.Top) - ($r2.Bottom - $r2.Top)
  if ($grew -ge 30 -and [Math]::Abs($r3.Bottom - $r2.Bottom) -le 4) { Ok "the top edge resizes (+$grew px)" }
  else { Problem "pulling the top edge up by 50: height changed by $grew, bottom moved by $($r3.Bottom - $r2.Bottom)" }
  Shot '5-taller'

  # 7. ✕: the window goes (to the tray, or Mono ends).
  Front $h
  $close = Cap $h 'Close'
  if (-not $close) { Problem 'no "Close" button found' }
  else {
    Click $close; Start-Sleep -Seconds 1; $proc.Refresh()
    if ($proc.HasExited) { Ok 'Close ends Mono' }
    elseif (-not [MonoWin]::IsWindowVisible($h)) { Ok 'Close hides the window (the tray)' }
    else { Problem 'Close did nothing' }
    Shot '6-closed'
  }
} catch {
  Note "stopped: $_"
} finally {
  if ($proc -and -not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
  $notes | Out-File -FilePath (Join-Path $Out 'notes.txt') -Encoding utf8
}
exit 0
