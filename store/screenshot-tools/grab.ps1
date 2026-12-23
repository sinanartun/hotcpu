param([int]$X,[int]$Y,[int]$W,[int]$H,[string]$Out)
Add-Type -AssemblyName System.Drawing
Add-Type 'using System.Runtime.InteropServices; public static class D { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'
[void][D]::SetProcessDPIAware()
$b = New-Object Drawing.Bitmap $W,$H
$g = [Drawing.Graphics]::FromImage($b)
$g.CopyFromScreen($X,$Y,0,0,(New-Object Drawing.Size $W,$H))
$g.Dispose(); $b.Save($Out,[Drawing.Imaging.ImageFormat]::Png); $b.Dispose(); $Out
