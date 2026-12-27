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
function Taskbar { [Win]::IsWindowVisible([Win]::FindWindow('Shell_TrayWnd', $null)) }
function Expect($what, $is, $want) {
  if ($is -ne $want) { Picture 'failed'; throw "$what is '$is' but should be '$want'" }
  Write-Host "ok: $what is $is"
}
function Start-Ui { $p = Start-Process $Exe -PassThru; Start-Sleep 6; if ($p.HasExited) { throw "sotaUI stopped by itself, code $($p.ExitCode)" }; $p }

if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer; Start-Sleep 8 }
$state = [Win]::State()
Write-Host "Windows taskbar visible: $(Taskbar), state $state"
Expect 'taskbar at the start' (Taskbar) $true
Start-Process notepad; Start-Sleep 3
Picture '1-before'

$p = Start-Ui
Picture '2-running'
Expect 'taskbar while sotaUI runs' (Taskbar) $false
$p.Refresh()
$cpu = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep 10; $p.Refresh()
Write-Host ("memory: {0:N1} MB private, {1:N1} MB working set" -f ($p.PrivateMemorySize64 / 1MB), ($p.WorkingSet64 / 1MB))
Write-Host ("processor time in 10 idle seconds: {0:N0} ms" -f ($p.TotalProcessorTime.TotalMilliseconds - $cpu))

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
