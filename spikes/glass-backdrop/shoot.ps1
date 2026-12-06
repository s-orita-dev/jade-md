# T3 の検証: 縞の窓を後ろに置き、glass-backdrop を各モードで開いて、画面から撮る（CopyFromScreen。DWM の合成後の色）
# 画面の鍵（verify と同じ %TEMP%\jade-verify-screen.lock）を取ってから動かす
param([string]$Exe, [string]$Out, [string[]]$Modes = @('none', 'gpui', 'dwm', 'mica'))
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint f);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
'@
[W]::SetProcessDPIAware() | Out-Null
$lock = Join-Path $env:TEMP 'jade-verify-screen.lock'
while ($true) {
  try { $fs = [IO.File]::Open($lock, 'CreateNew', 'Write'); $fs.Close(); break } catch { Write-Output '画面の鍵を待っています'; Start-Sleep 5 }
}
@{ repo = 'spikes/glass-backdrop'; pid = $PID; at = (Get-Date).ToString('o') } | ConvertTo-Json | Set-Content $lock -Encoding UTF8
New-Item -ItemType Directory -Force $Out | Out-Null
try {
  # 後ろの縞の窓（白・黒・赤・青の縦縞）
  $f = New-Object Windows.Forms.Form
  $f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'
  $sc = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  $f.Bounds = $sc
  $img = New-Object Drawing.Bitmap $sc.Width, $sc.Height
  $ig = [Drawing.Graphics]::FromImage($img)
  $cols = @('White', 'Black', 'Red', 'RoyalBlue')
  $w = [int]($sc.Width / 16)
  for ($i = 0; $i -lt 16; $i++) { $ig.FillRectangle((New-Object Drawing.SolidBrush ([Drawing.Color]::FromName($cols[$i % 4]))), $i * $w, 0, $w, $sc.Height) }
  $f.BackgroundImage = $img
  # ほかの窓（別の会話の jade-gpui など）より前に出す。前面に出す権利が無くても効くように、最前面にする
  $f.TopMost = $true
  $f.Show(); $f.Refresh(); [Windows.Forms.Application]::DoEvents()
  foreach ($m in $Modes) {
    foreach ($scheme in @('dark', 'light')) {
      $p = Start-Process $Exe -ArgumentList $m, $scheme -PassThru -RedirectStandardOutput (Join-Path $Out "$m-$scheme.log")
      $h = [IntPtr]::Zero
      for ($i = 0; $i -lt 50 -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200; $p.Refresh(); $h = $p.MainWindowHandle }
      [W]::SetForegroundWindow($h) | Out-Null
      [W]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x3) | Out-Null # HWND_TOPMOST・SWP_NOSIZE|SWP_NOMOVE
      for ($k = 0; $k -lt 15; $k++) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 100 }
      [Windows.Forms.Application]::DoEvents()
      $r = New-Object W+RECT; [W]::GetWindowRect($h, [ref]$r) | Out-Null
      $bmp = New-Object Drawing.Bitmap ($r.Right - $r.Left), ($r.Bottom - $r.Top)
      $g = [Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
      $bmp.Save((Join-Path $Out "$m-$scheme.png")); $g.Dispose(); $bmp.Dispose()
      Stop-Process -Id $p.Id
      Write-Output "$m-$scheme"
    }
  }
  $f.Close()
} finally { Remove-Item $lock -Force -ErrorAction SilentlyContinue }
