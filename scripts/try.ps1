# Starts sotaUI for a few seconds and checks the promise that matters most: whatever happens to
# sotaUI, the Windows taskbar comes back. Also takes pictures and measures memory.
param([string]$Exe, [string]$Out)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
$Exe = (Resolve-Path $Exe).Path

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [StructLayout(LayoutKind.Sequential)] public struct Bar { public int size; public IntPtr hwnd; public uint msg, edge; public int l, t, r, b; public IntPtr p; }
  [DllImport("shell32.dll")] public static extern IntPtr SHAppBarMessage(uint m, ref Bar b);
  public delegate bool Each(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct Area { public int l, t, r, b; }
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Area a);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, int d, IntPtr i);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr i);
  // Visible windows of this kind that are larger than a line, the one in front first.
  public static IntPtr[] Windows(string kind) {
    var all = new System.Collections.Generic.List<IntPtr>();
    EnumWindows((h, l) => { var s = new System.Text.StringBuilder(200); GetClassName(h, s, 200); Area a; GetWindowRect(h, out a);
      if (s.ToString() == kind && IsWindowVisible(h) && a.b - a.t > 20) all.Add(h); return true; }, IntPtr.Zero);
    return all.ToArray();
  }
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int n);
  // Normal windows with a title bar that are not minimized.
  static System.Collections.Generic.List<IntPtr> Normal() {
    var all = new System.Collections.Generic.List<IntPtr>();
    EnumWindows((h, l) => { if (IsWindowVisible(h) && !IsIconic(h) && (GetWindowLong(h, -16) & 0x20000) != 0 && Title(h) != "") all.Add(h); return true; }, IntPtr.Zero);
    return all;
  }
  public static string Open() { var t = new System.Collections.Generic.List<string>(); foreach (var h in Normal()) t.Add(Title(h)); return t.Count + " " + string.Join(", ", t); }
  public static void Minimize() { foreach (var h in Normal()) ShowWindow(h, 6); }
  public static string Title(IntPtr h) { var s = new System.Text.StringBuilder(200); GetWindowText(h, s, 200); return s.ToString(); }
  public struct Spot { public int x, y; }
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Spot p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint n);
  // The window at this place of the screen.
  public static string Under(int x, int y) { var h = GetAncestor(WindowFromPoint(new Spot { x = x, y = y }), 2);
    var s = new System.Text.StringBuilder(200); GetClassName(h, s, 200); return s + " '" + Title(h) + "'"; }
  public static void Click(int x, int y, bool right) {
    SetCursorPos(x, y); System.Threading.Thread.Sleep(150); mouse_event(right ? 8u : 2u, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(40); mouse_event(right ? 16u : 4u, 0, 0, 0, IntPtr.Zero); }
  public static void Down(byte k) { keybd_event(k, 0, 0, IntPtr.Zero); }
  public static void Up(byte k) { keybd_event(k, 0, 2, IntPtr.Zero); }
  public static void Press(byte k) { Down(k); System.Threading.Thread.Sleep(40); Up(k); }
  public static long State() { var b = new Bar(); b.size = Marshal.SizeOf(b); return (long)SHAppBarMessage(4, ref b); }
}
'@
[Win]::SetProcessDPIAware() | Out-Null

function Picture($name) {
  try {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($i)
    $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $i.Save((Join-Path $Out "$name.png"))
  } catch { Write-Host "no picture: $_" }
}
# sotaUI has a hidden window of the same name, so every one of them counts.
function Taskbar { [Win]::Windows('Shell_TrayWnd').Count -gt 0 }
function Expect($what, $is, $want) {
  if ($is -ne $want) { Picture 'failed'; throw "$what is '$is' but should be '$want'" }
  Write-Host "ok: $what is $is"
}
# Which program opened a console window.
function Consoles {
  $all = Get-CimInstance Win32_Process
  $all | Where-Object Name -in 'wsl.exe', 'WindowsTerminal.exe', 'OpenConsole.exe' | ForEach-Object {
    $parent = $_.ParentProcessId; Write-Host "console: $($_.Name), started by $(($all | Where-Object ProcessId -eq $parent).Name) at $($_.CreationDate.ToString('HH:mm:ss')), now $(Get-Date -Format HH:mm:ss)" }
}
function Threads($p) { $t = @{}; $p.Refresh(); foreach ($i in $p.Threads) { $t[$i.Id] = $i.TotalProcessorTime.TotalMilliseconds }; $t }
function Start-Ui { $p = Start-Process $Exe -PassThru; Start-Sleep 6; if ($p.HasExited) { throw "sotaUI stopped by itself, code $($p.ExitCode)" }; $p }

# A new Windows asks about privacy settings over the whole screen, which hides everything else.
$oobe = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE'
New-Item -Force $oobe | Out-Null
Set-ItemProperty $oobe DisablePrivacyExperience 1 -Type DWord
Get-Process WWAHost, CloudExperienceHost* -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "closed: $($_.Name)"; $_ | Stop-Process -Force -ErrorAction SilentlyContinue }
Start-Sleep 2; Picture '0-start'
# If it is still there, its button has to be pressed twice. Otherwise only Start may be open.
if (Get-Process WWAHost, CloudExperienceHost* -ErrorAction SilentlyContinue) {
  [Win]::Press(0x23); [Win]::Press(0x20); Start-Sleep 3; [Win]::Press(0x20); Start-Sleep 2
}
if ([Win]::Title([Win]::GetForegroundWindow()) -in 'Start', 'Search') { [Win]::Press(0x1B); Start-Sleep 1 }

$failed = $false
try {
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer; Start-Sleep 8 }
$state = [Win]::State()
Write-Host "Windows taskbar visible: $(Taskbar), state $state"
Write-Host "sound devices: $(@(Get-CimInstance Win32_SoundDevice).Count) (without one, songs cannot play)"
Expect 'taskbar at the start' (Taskbar) $true
$bar = [Win]::Windows('Shell_TrayWnd')[0]
Start-Process notepad; Start-Sleep 3
Picture '1-before'
Consoles
$shell = New-Object -ComObject Shell.Application
$shell.MinimizeAll(); Start-Sleep 2; Write-Host "windows left by 'show desktop' without sotaUI: $([Win]::Open())"
$shell.UndoMinimizeAll(); Start-Sleep 1

$p = Start-Ui
Picture '2-running'
Expect 'taskbar while sotaUI runs' (Taskbar) $false
# Explorer shows it again now and then.
1..3 | ForEach-Object { [Win]::ShowWindow($bar, 8) | Out-Null; Start-Sleep -Milliseconds 300 }
Expect 'taskbar after Explorer showed it again' (Taskbar) $false
$p.Refresh()
Consoles
$cpu = $p.TotalProcessorTime.TotalMilliseconds; $threads = Threads $p; Start-Sleep 10; $p.Refresh()
Write-Host ("memory: {0:N1} MB private, {1:N1} MB working set" -f ($p.PrivateMemorySize64 / 1MB), ($p.WorkingSet64 / 1MB))
Write-Host ("processor time in 10 idle seconds: {0:N0} ms" -f ($p.TotalProcessorTime.TotalMilliseconds - $cpu))

$now = Threads $p
$now.Keys | Where-Object { $now[$_] -gt $threads[$_] } | ForEach-Object { Write-Host "  thread ${_}: $($now[$_] - $threads[$_]) ms, $($now[$_]) ms in all" }
Get-Process sotaui | ForEach-Object { Write-Host ("  copy {0}: {1:N1} MB private" -f $_.Id, ($_.PrivateMemorySize64 / 1MB)) }

Stop-Process -Id $p.Id -Force; Start-Sleep 3
Expect 'taskbar after sotaUI was killed' (Taskbar) $true
Expect 'taskbar state after sotaUI was killed' ([Win]::State()) $state
Picture '3-after-kill'

$p = Start-Ui
Expect 'taskbar while sotaUI runs again' (Taskbar) $false
Start-Process $Exe '--quit' -Wait; Start-Sleep 2
Expect 'sotaUI has closed' $p.HasExited $true
Expect 'taskbar after closing sotaUI' (Taskbar) $true
Expect 'taskbar state after closing sotaUI' ([Win]::State()) $state
Expect 'copies of sotaUI still running' @(Get-Process sotaui -ErrorAction SilentlyContinue).Count 0
} catch {
  Write-Host "FAILED: $_"
  $failed = $true
  Get-Process sotaui -ErrorAction SilentlyContinue | Stop-Process -Force
}

# ---------------------------------------------------------------- how it looks and reacts
# Nothing below counts as a failure: every step only leaves a picture or a line of text behind.
$ErrorActionPreference = 'Continue'
$demo = Join-Path $env:PUBLIC 'Demo'
New-Item -ItemType Directory -Force "$demo\Folder" | Out-Null
Copy-Item (Join-Path (Split-Path $Exe) '*.mp?') $demo
1..60 | ForEach-Object { "Line $_ of a text" } | Set-Content "$demo\Notes.txt"
Copy-Item (Join-Path $Out '1-before.png') "$demo\Picture.png" -ErrorAction SilentlyContinue
function Count($kind) { [Win]::Windows($kind).Count }
function Front($kind) { $w = [Win]::Windows($kind) | Select-Object -First 1; if ($w) { [Win]::SetForegroundWindow($w) | Out-Null }; $w }
# How long after a key press a new window of sotaUI is there. Others may close meanwhile, so
# counting them is not enough.
function Wait-New($before) {
  $watch = [Diagnostics.Stopwatch]::StartNew()
  do { $new = @([Win]::Windows('sotaUI') | Where-Object { $_ -notin $before }) } while (-not $new -and $watch.ElapsedMilliseconds -lt 2000)
  $watch.ElapsedMilliseconds
}

Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
# GitHub's machine shows a question of the Linux subsystem that takes the keys and, when it is
# answered, keeps the machine busy. It goes away by itself after a minute.
Wait-Process -Name wsl -Timeout 75 -ErrorAction SilentlyContinue; Consoles
$p = Start-Ui
Start-Process $Exe "--files $demo"; Start-Sleep 5
$files = Front 'sotaUI files'
if ($files) { [Win]::MoveWindow($files, 10, 10, 960, 620, $true) | Out-Null }
Start-Sleep 2; Picture '4-explorer'
[Win]::Press(0x24); Start-Sleep 1; [Win]::Press(0x28); Start-Sleep 1; Picture '5-selected'
foreach ($y in 215, 243, 270) {
  $before = [Win]::Windows('sotaUI'); [Win]::Click(300, $y, $true); Write-Host "menu of a file: there $(Wait-New $before) ms after letting go"
  Start-Sleep 1; if ($y -eq 215) { Picture '6-menu' }; [Win]::Press(0x1B); Start-Sleep 1
  if ($y -ne 215) { Picture "5-details-$y" }
}
[Win]::Click(600, 520, $true); Start-Sleep 1; Picture '6-menu-folder'; [Win]::Press(0x26); [Win]::Press(0x1B); Start-Sleep 1
[Win]::Click(80, 160, $true); Start-Sleep 1; Picture '6-menu-place'; [Win]::Press(0x1B); Start-Sleep 1
# The files are Folder, Notes, Picture, Song, Video.
[Win]::Press(0x23); Start-Sleep 2; [Win]::Press(0x20); Start-Sleep 5; Picture '7-video'; Start-Sleep 8; Picture '7-video-later'
[Win]::Press(0x26); Start-Sleep 5; Picture '8-song'
[Win]::Press(0x26); Start-Sleep 2; Picture '8-picture'; [Win]::Press(0x26); Start-Sleep 2; Picture '8-text'
[Win]::Press(0x20); Start-Sleep 1

# Folders that other programs open.
Start-Process explorer.exe $env:SystemRoot; Start-Sleep 6; Picture '9-taken-over'
Write-Host "Windows' explorer windows: $(Count 'CabinetWClass') (0 is right), ours: $(Count 'sotaUI files') (2 is right)"
Start-Process explorer.exe "/select,`"$demo\Song.mp3`""; Start-Sleep 6; Picture '10-show-in-folder'
Write-Host "Windows' explorer windows: $(Count 'CabinetWClass') (0 is right), ours: $(Count 'sotaUI files') (3 is right)"
Start-Process control.exe; Start-Sleep 6; Picture '11-control-panel'
Write-Host "Windows' explorer windows: $(Count 'CabinetWClass') (1 is right)"

# The page a new window starts with.
Start-Process $Exe '--files'; Start-Sleep 5; Picture '11-home'

# The window switcher.
foreach ($i in 1..3) {
  $before = [Win]::Windows('sotaUI'); [Win]::Down(0x12); [Win]::Press(9)
  Write-Host "Alt+Tab: there after $(Wait-New $before) ms"
  Start-Sleep -Milliseconds 500; if ($i -eq 3) { Picture '12-switcher' }
  [Win]::Up(0x12); Start-Sleep 1; Write-Host "in front now: $([Win]::Title([Win]::GetForegroundWindow()))"
}

# The menu on the desktop.
$shell.MinimizeAll(); Start-Sleep 2; Write-Host "windows left by 'show desktop' with sotaUI: $([Win]::Open())"
[Win]::Minimize(); Start-Sleep 1
foreach ($x in 620, 640, 660, 680, 740) {
  Write-Host "under the mouse: $([Win]::Under($x, 420))"
  $before = [Win]::Windows('sotaUI'); [Win]::Click($x, 420, $true); Write-Host "menu of the desktop: there $(Wait-New $before) ms after letting go, $(@($before).Count) windows before"
  Start-Sleep 1; Write-Host "  a second later: $(Count 'sotaUI') windows, in front: '$([Win]::Title([Win]::GetForegroundWindow()))'"
  if ($x -ne 740) { [Win]::Press(0x1B); Start-Sleep 1; Write-Host "  after Escape: $(Count 'sotaUI')" }
}
[Win]::Press(0x28); [Win]::Press(0x27); Start-Sleep 1; Picture '12-desktop-menu'
[Win]::Press(0x1B); [Win]::Press(0x1B); Start-Sleep 1
[Win]::Click(38, 40, $true); Start-Sleep 2; Picture '12-desktop-file'; [Win]::Press(0x1B); Start-Sleep 1
$shell.UndoMinimizeAll(); Start-Sleep 2

# The bar and its panels.
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
[Win]::SetCursorPos($screen.Width / 2, $screen.Height - 1) | Out-Null; Start-Sleep 1; Picture '13-bar'
$area = New-Object Win+Area
foreach ($w in [Win]::Windows('sotaUI')) { [Win]::GetWindowRect($w, [ref]$area) | Out-Null; Write-Host "window $($area.l) $($area.t) $($area.r) $($area.b)" }
$bar = [Win]::Windows('sotaUI') | ForEach-Object { [Win]::GetWindowRect($_, [ref]$area) | Out-Null; $area } | Where-Object { $_.b -le $screen.Height -and $_.b -gt $screen.Height - 60 } | Select-Object -First 1
if ($bar) {
  $y = [int](($bar.t + $bar.b) / 2)
  [Win]::Click($bar.r - 50, $y, $false); Start-Sleep 2; Picture '14-calendar'
  [Win]::Click($bar.r - 125, $y, $false); Start-Sleep 2; Picture '15-quick'
  [Win]::Press(0x1B); Start-Sleep 1
}
Write-Host "still running: $(-not $p.HasExited)"
Start-Process $Exe '--quit' -Wait; Start-Sleep 2

# Over a program run as administrator. Everything here runs with full rights, so sotaUI is started
# with the rights of a normal user instead.
Start-Process runas.exe "/trustlevel:0x20000 `"$Exe`""; Start-Sleep 7
Write-Host "sotaUI with normal rights: $(@(Get-Process sotaui -ErrorAction SilentlyContinue).Count) copies"
Start-Process mmc.exe eventvwr.msc; Start-Sleep 8
$mmc = Front 'MMCMainFrame'; Start-Sleep 1
Write-Host "in front: $([Win]::Title([Win]::GetForegroundWindow()))"
$before = [Win]::Windows('sotaUI'); [Win]::Down(0x12); [Win]::Press(9)
Write-Host "Alt+Tab over an administrator's program: there after $(Wait-New $before) ms (2000 means never)"
Start-Sleep -Milliseconds 400; Picture '16-over-admin'
[Win]::Press(9); Start-Sleep -Milliseconds 300; [Win]::Up(0x12); Start-Sleep 1
Write-Host "in front now: $([Win]::Title([Win]::GetForegroundWindow()))"
Picture '17-after'
Get-Process sotaui -ErrorAction SilentlyContinue | Stop-Process -Force
if ($failed) { exit 1 }
exit 0
