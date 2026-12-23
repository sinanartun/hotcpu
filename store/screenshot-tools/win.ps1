param([int]$ProcId, [string]$Action = "list", [string]$OutDir = "", [long]$Hwnd = 0)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class W {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out RECT r, int s);
  public static List<IntPtr> ForPid(uint pid) {
    var list = new List<IntPtr>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid) list.Add(h); return true; }, IntPtr.Zero);
    return list;
  }
}
"@
function Info($h) {
  $t = New-Object Text.StringBuilder 256; [void][W]::GetWindowText($h, $t, 256)
  $c = New-Object Text.StringBuilder 256; [void][W]::GetClassName($h, $c, 256)
  $r = New-Object W+RECT; [void][W]::DwmGetWindowAttribute($h, 9, [ref]$r, 16)
  [pscustomobject]@{ Hwnd = [long]$h; Visible = [W]::IsWindowVisible($h); Title = $t.ToString(); Class = $c.ToString(); X = $r.L; Y = $r.T; W = $r.R - $r.L; H = $r.B - $r.T }
}
$wins = [W]::ForPid([uint32]$ProcId) | ForEach-Object { Info $_ }
if ($Action -eq "list") { $wins | Format-Table -AutoSize | Out-String -Width 300 }
elseif ($Action -eq "capture") {
  foreach ($w in ($wins | Where-Object { $_.Visible -and $_.W -gt 40 -and $_.H -gt 40 })) {
    $h = [IntPtr]$w.Hwnd
    $wr = New-Object W+RECT; [void][W]::GetWindowRect($h, [ref]$wr)
    $bw = $wr.R - $wr.L; $bh = $wr.B - $wr.T
    $bmp = New-Object Drawing.Bitmap $bw, $bh
    $g = [Drawing.Graphics]::FromImage($bmp); $hdc = $g.GetHdc()
    [void][W]::PrintWindow($h, $hdc, 2); $g.ReleaseHdc($hdc); $g.Dispose()
    # crop to DWM frame (drops invisible resize borders)
    $cx = $w.X - $wr.L; $cy = $w.Y - $wr.T
    $crop = $bmp.Clone((New-Object Drawing.Rectangle $cx, $cy, $w.W, $w.H), $bmp.PixelFormat)
    $name = ($w.Title -replace '[^\w]+', '_'); if (-not $name) { $name = "win" }
    $file = Join-Path $OutDir ("{0}_{1}.png" -f $name, $w.Hwnd)
    $crop.Save($file, [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose(); $crop.Dispose()
    "{0} {1}x{2} at {3},{4}" -f $file, $w.W, $w.H, $w.X, $w.Y
  }
}
elseif ($Action -eq "trayclick") {
  # WinForms NotifyIcon callback message = WM_USER + 1024; lParam = mouse message
  $h = [IntPtr]$Hwnd
  [void][W]::PostMessage($h, 0x800, [IntPtr]1, [IntPtr]0x201)
  [void][W]::PostMessage($h, 0x800, [IntPtr]1, [IntPtr]0x202)
}
