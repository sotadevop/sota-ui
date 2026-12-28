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
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int n);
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
  public static void Click(int x, int y, bool right) {
    SetCursorPos(x, y); System.Threading.Thread.Sleep(150); mouse_event(right ? 8u : 2u, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(40); mouse_event(right ? 16u : 4u, 0, 0, 0, IntPtr.Zero); }
  public static void Down(byte k) { keybd_event(k, 0, 0, IntPtr.Zero); }
  public static void Up(byte k) { keybd_event(k, 0, 2, IntPtr.Zero); }
  public static void Press(byte k) { Down(k); System.Threading.Thread.Sleep(40); Up(k); }
  public static long State() { var b = new Bar(); b.size = Marshal.SizeOf(b); return (long)SHAppBarMessage(4, ref b); }
}
'@

$ErrorActionPreference = 'Continue'
$files = (Resolve-Path files).Path
$env:SOTAUI_NOTES = "$files\notes.txt"
foreach ($n in 'Video.mp4', 'Song.mp3') { foreach ($how in 'sleeps', 'answers') { Start-Process ./files/sotaui.exe "--play $files\$n $how" -Wait } }
Get-Content $env:SOTAUI_NOTES; Remove-Item $env:SOTAUI_NOTES
Write-Host '#### in the app'
# A new Windows asks about privacy settings over the whole screen, which hides everything else.
$oobe = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE'
New-Item -Force $oobe | Out-Null
Set-ItemProperty $oobe DisablePrivacyExperience 1 -Type DWord
Get-Process WWAHost, CloudExperienceHost* -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "closed: $($_.Name)"; $_ | Stop-Process -Force -ErrorAction SilentlyContinue }
Start-Sleep 2
# If it is still there, its button has to be pressed twice. Otherwise only Start may be open.
if (Get-Process WWAHost, CloudExperienceHost* -ErrorAction SilentlyContinue) {
  [Win]::Press(0x23); [Win]::Press(0x20); Start-Sleep 3; [Win]::Press(0x20); Start-Sleep 2
}
if ([Win]::Title([Win]::GetForegroundWindow()) -in 'Start', 'Search') { [Win]::Press(0x1B); Start-Sleep 1 }

New-Item -ItemType Directory demo | Out-Null; Copy-Item files/Song.mp3, files/Video.mp4 demo
$demo = (Resolve-Path demo).Path
Start-Process ./files/sotaui.exe; Start-Sleep 6
Start-Process ./files/sotaui.exe "--files $demo"; Start-Sleep 7
$w = [Win]::Windows('sotaUI files') | Select-Object -First 1
[Win]::SetForegroundWindow($w) | Out-Null; [Win]::MoveWindow($w, 10, 10, 960, 620, $true) | Out-Null; Start-Sleep 1
[Win]::Click(300, 215, $false); Start-Sleep 1; Write-Host "in front: $([Win]::Title([Win]::GetForegroundWindow()))"; [Win]::Press(0x20); Start-Sleep 12
[Win]::Press(0x26); Start-Sleep 7
Get-Content $env:SOTAUI_NOTES -ErrorAction Continue
Write-Host "in front: $([Win]::Title([Win]::GetForegroundWindow()))"
Get-Process sotaui -ErrorAction SilentlyContinue | Stop-Process -Force
exit 0
