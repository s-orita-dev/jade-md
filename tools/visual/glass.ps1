# すりガラス（設定の windowGlass）の見た目を、Electron 版 Jade と jade-gpui で並べて測る。
#   後ろに単色の窓（黒・白・赤・青）を置き、同じ位置・同じテーマ・すりガラスをオンで開いて、画面から撮る（CopyFromScreen。DWM の合成後の色）。
#   前面のとき（active）と、後ろの窓を前面にしたとき（inactive）の両方を撮り、タイトルバー・サイドバー・本文の地の色を測る。
#   これまでの撮り比べ（run.ps1）は windowGlass = false だけで、すりガラスは Electron 版と 1 度も並べていなかった（R92）。
#
#   powershell -NoProfile -File tools\visual\glass.ps1                        … 4 テーマ × 4 色 × 2 アプリ
#   powershell -NoProfile -File tools\visual\glass.ps1 -Themes light -Apps gpui
#
# 出力: <リポジトリ>\.audit\glass\<時刻>\<アプリ>-<テーマ>-<後ろの色>-<active|inactive>.png と colors.tsv
# 前提: release 版の jade-gpui（target\release\jade-gpui.exe）、Electron 版の作業ツリー（-Jade。node_modules\electron が要る）。
# Electron 版の設定は一時のフォルダ（KM_TEST_USER_DATA）に置き、%APPDATA%\Jade には触れない。jade-gpui も APPDATA を一時のフォルダに向ける。
# 画面の鍵（%TEMP%\jade-verify-screen.lock）は drive.ps1 と同じ決まりで取り、終わったら返す。
param(
    [string]$Jade = 'C:\projects\Jade',
    [string[]]$Themes = @('light', 'dark'),
    [string[]]$Backs = @('Black', 'White', 'Red', 'RoyalBlue'),
    [string[]]$Apps = @('electron', 'gpui'),
    # 形（frame・block）。窓枠は本文の欄の地が帯の地と重なって、ほとんど透けない。ブロックは 1 枚なので透ける
    [string]$Shape = 'frame',
    # すりガラスをオフにして測る（オフのときに、前と見た目が変わっていないかを見る）
    [switch]$NoGlass,
    [string]$Out = ''
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $Out) { $Out = Join-Path $repo (".audit\glass\" + (Get-Date -Format 'yyyyMMdd-HHmmss')) }
$gpuiExe = Join-Path $repo 'target\release\jade-gpui.exe'
$electronExe = Join-Path $Jade 'node_modules\electron\dist\electron.exe'
if ($Apps -contains 'gpui' -and -not (Test-Path $gpuiExe)) { throw 'release 版の jade-gpui がありません（cargo build --release -p jade-gpui）' }
if ($Apps -contains 'electron' -and -not (Test-Path $electronExe)) { throw "Electron がありません: $electronExe" }

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class GlassWin {
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern int GetWindowTextLength(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  // pid の、見えていて題のある、いちばん大きい最上位の窓（Electron は隠れた窓もいくつか持つので、MainWindowHandle は当てにならない）
  public static IntPtr FindMain(uint pid) {
    IntPtr best = IntPtr.Zero; long area = 0;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p != pid || !IsWindowVisible(h) || GetWindowTextLength(h) == 0) return true;
      RECT r; GetWindowRect(h, out r);
      long a = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
      if (a > area && r.Right - r.Left < 10000 && r.Bottom - r.Top < 10000) { area = a; best = h; }
      return true;
    }, IntPtr.Zero);
    return best;
  }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
'@
[GlassWin]::SetProcessDPIAware() | Out-Null

# ---- 画面の鍵（drive.ps1 と同じ中身。古い鍵の判断は screen-lock.ps1） ----
. (Join-Path $repo '.claude\skills\verify\scripts\screen-lock.ps1')
$lockFile = Join-Path $env:TEMP 'jade-verify-screen.lock'
function Enter-ScreenLock {
    $start = Get-Date
    while ($true) {
        try {
            $fs = [IO.File]::Open($lockFile, 'CreateNew', 'Write'); $fs.Close()
            $now = (Get-Date).ToString('o')
            @{ repo = $repo; pid = $PID; at = $now; touched = $now } | ConvertTo-Json | Set-Content $lockFile -Encoding UTF8
            return
        } catch {
            $lock = try { Get-Content $lockFile -Raw -Encoding UTF8 | ConvertFrom-Json } catch { $null }
            if ($lock) {
                $alive = [int]$lock.pid -ne 0 -and [bool](Get-Process -Id ([int]$lock.pid) -ErrorAction SilentlyContinue)
                if ((Test-LockExpired $lock $alive (Get-Date)) -ne '') { Remove-Item $lockFile -Force -ErrorAction SilentlyContinue; continue }
            }
            if (((Get-Date) - $start).TotalMinutes -gt 30) { throw '画面の鍵を 30 分取れません' }
            Write-Output "画面の鍵を待っています（$($lock.repo)）"
            Start-Sleep 10
        }
    }
}
function Update-ScreenLock {
    $now = (Get-Date).ToString('o')
    $lock = Get-Content $lockFile -Raw -Encoding UTF8 | ConvertFrom-Json
    @{ repo = $repo; pid = $PID; at = $lock.at; touched = $now } | ConvertTo-Json | Set-Content $lockFile -Encoding UTF8
}

function Wait-Pump([int]$ms) {
    $end = (Get-Date).AddMilliseconds($ms)
    while ((Get-Date) -lt $end) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 50 }
}

# 窓を前面にする（別の窓が前にあると効かないので、Alt を押して離してから）
function Set-Front($h) {
    for ($i = 0; $i -lt 3 -and [GlassWin]::GetForegroundWindow() -ne $h; $i++) {
        [GlassWin]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero)
        [GlassWin]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero)
        [void][GlassWin]::SetForegroundWindow($h)
        Wait-Pump 300
    }
    [GlassWin]::GetForegroundWindow() -eq $h
}

# 小さな四角（16×16）の色の中央値（文字や線が混ざっても地の色を返す）
function Get-PatchColor($bmp, [int]$x, [int]$y) {
    $rs = @(); $gs = @(); $bs = @()
    for ($dx = 0; $dx -lt 16; $dx++) { for ($dy = 0; $dy -lt 16; $dy++) {
        $c = $bmp.GetPixel([Math]::Min($bmp.Width - 1, $x + $dx), [Math]::Min($bmp.Height - 1, $y + $dy))
        $rs += $c.R; $gs += $c.G; $bs += $c.B
    } }
    $mid = { param($a) ($a | Sort-Object)[[int]($a.Count / 2)] }
    '#{0:x2}{1:x2}{2:x2}' -f (& $mid $rs), (& $mid $gs), (& $mid $bs)
}

# 測る所（窓の左上からの物理ピクセル。125% で 1280×800 の窓）: タイトルバーの空き所・サイドバーの一覧の下の空き所・本文の右下の空き所
$winW = 1600; $winH = 1000
$points = [ordered]@{ titlebar = @(260, 8); sidebar = @(200, 600); body = @(1300, 880) }

# 一時のメモのフォルダ（メモ 1 つ。ホーム画面を出す）
function New-TempVault($dir) {
    $v = Join-Path $dir 'vault'
    New-Item -ItemType Directory -Force $v | Out-Null
    [IO.File]::WriteAllText((Join-Path $v 'メモ.md'), "# メモ`n本文`n", (New-Object Text.UTF8Encoding $false))
    $v
}

function Start-App($app, $theme, $dir) {
    $vault = New-TempVault $dir
    $utf8 = New-Object Text.UTF8Encoding $false
    if ($app -eq 'electron') {
        $ud = Join-Path $dir 'userdata'
        New-Item -ItemType Directory -Force $ud | Out-Null
        [IO.File]::WriteAllText((Join-Path $ud 'roots.json'), (ConvertTo-Json @(@{ name = 'vault'; dir = $vault }) -Compress), $utf8)
        [IO.File]::WriteAllText((Join-Path $ud 'ui-state.json'), (@{ prefs = @{ theme = $theme; shape = $Shape; windowGlass = -not $NoGlass } } | ConvertTo-Json -Compress), $utf8)
        $psi = New-Object Diagnostics.ProcessStartInfo $electronExe
        $psi.Arguments = '"' + $Jade + '"'
        $psi.UseShellExecute = $false
        [void]$psi.EnvironmentVariables.Remove('ELECTRON_RUN_AS_NODE')
        $psi.EnvironmentVariables['KM_TEST_USER_DATA'] = $ud
        $psi.EnvironmentVariables['KM_TEST_PICK_DIRS'] = $vault
        $psi.EnvironmentVariables['KM_TEST_EXPORT_DIR'] = (Join-Path $dir 'export')
        return [Diagnostics.Process]::Start($psi)
    }
    $ad = Join-Path $dir 'AppData'
    New-Item -ItemType Directory -Force (Join-Path $ad 'jade-gpui') | Out-Null
    $ui = @{ prefs = @{ theme = $theme; shape = $Shape; windowGlass = -not $NoGlass; hotkey = '' }; showPanel = $false; window = @{ x = 40; y = 40; w = 1280; h = 800; maximized = $false } }
    [IO.File]::WriteAllText((Join-Path $ad 'jade-gpui\ui-state.json'), ($ui | ConvertTo-Json -Depth 4 -Compress), $utf8)
    $psi = New-Object Diagnostics.ProcessStartInfo $gpuiExe
    $psi.Arguments = '"' + $vault + '"'
    $psi.UseShellExecute = $false
    $psi.EnvironmentVariables['APPDATA'] = $ad
    $psi.EnvironmentVariables['LOCALAPPDATA'] = $ad
    [Diagnostics.Process]::Start($psi)
}

New-Item -ItemType Directory -Force $Out | Out-Null
$tsv = Join-Path $Out 'colors.tsv'
"app`ttheme`tback`tstate`ttitlebar`tsidebar`tbody" | Set-Content $tsv -Encoding UTF8
Enter-ScreenLock
$form = $null
try {
    # 後ろの単色の窓（作業領域いっぱい。ほかの窓より前に出すため最前面）
    $form = New-Object Windows.Forms.Form
    $form.FormBorderStyle = 'None'; $form.StartPosition = 'Manual'; $form.ShowInTaskbar = $false
    $form.Bounds = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
    $form.TopMost = $true
    $form.Show(); Wait-Pump 300
    foreach ($app in $Apps) {
        foreach ($theme in $Themes) {
            $dir = Join-Path $env:TEMP ("jade-glass-" + [Guid]::NewGuid().ToString('N').Substring(0, 8))
            $p = Start-App $app $theme $dir
            try {
                $h = [IntPtr]::Zero
                for ($i = 0; $i -lt 100 -and $h -eq [IntPtr]::Zero; $i++) { Wait-Pump 200; $h = [GlassWin]::FindMain([uint32]$p.Id) }
                if ($h -eq [IntPtr]::Zero) { throw "$app の窓が出ません" }
                Wait-Pump 2500 # 描き終わるまで
                # 同じ位置・同じ大きさ（物理ピクセル）。最前面にして、後ろの窓より前に置く
                [void][GlassWin]::SetWindowPos($h, [IntPtr](-1), 50, 50, $winW, $winH, 0x40)
                Wait-Pump 800
                # 一覧のメモ（vault の下の「メモ」の行）を押して開き、本文の地（メモを開いた画面。すりガラスで半透明になる所）を測れるようにする。
                # 押した後は、マウスを窓の外へ出す（行がマウスを乗せた色のまま撮らない）
                if (Set-Front $h) {
                    [void][GlassWin]::SetCursorPos(50 + 175, 50 + 205)
                    [GlassWin]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); [GlassWin]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero)
                    Wait-Pump 1500
                    [void][GlassWin]::SetCursorPos(5, 5)
                }
                foreach ($back in $Backs) {
                    Update-ScreenLock
                    $form.BackColor = [Drawing.Color]::FromName($back); $form.Refresh(); Wait-Pump 300
                    foreach ($state in @('active', 'inactive')) {
                        $front = if ($state -eq 'active') { Set-Front $h } else { Set-Front $form.Handle }
                        if (-not $front) { Write-Output "前面にできません: $app $theme $back $state" }
                        # 後ろの窓を前面にしても、重なりはアプリを上に保つ（前面にはしない。SWP_NOMOVE|NOSIZE|NOACTIVATE）
                        [void][GlassWin]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x13)
                        Wait-Pump 1200 # DWM が前面・背面の下地を切り替え終わるまで
                        # 撮るのは置いた場所（窓の大きさが変わっていたら記録する）
                        $r = New-Object GlassWin+RECT; [void][GlassWin]::GetWindowRect($h, [ref]$r)
                        if ($r.Left -ne 50 -or $r.Top -ne 50 -or ($r.Right - $r.Left) -ne $winW -or ($r.Bottom - $r.Top) -ne $winH) {
                            Write-Output "窓の位置・大きさが変わった: $app $theme $back $state ($($r.Left),$($r.Top),$($r.Right),$($r.Bottom))"
                        }
                        $bmp = New-Object Drawing.Bitmap $winW, $winH
                        $g = [Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen(50, 50, 0, 0, $bmp.Size)
                        $bmp.Save((Join-Path $Out "$app-$theme-$back-$state.png"))
                        $cols = foreach ($k in $points.Keys) { Get-PatchColor $bmp $points[$k][0] $points[$k][1] }
                        "$app`t$theme`t$back`t$state`t$($cols -join "`t")" | Add-Content $tsv -Encoding UTF8
                        $g.Dispose(); $bmp.Dispose()
                    }
                }
            } finally {
                if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; $p.WaitForExit(5000) | Out-Null }
                # Electron は子のプロセス（画面・GPU）を残すことがある。一時フォルダの設定を使っているものだけを止める
                Get-CimInstance Win32_Process -Filter "Name = 'electron.exe'" -ErrorAction SilentlyContinue |
                    Where-Object { $_.CommandLine -like "*$dir*" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
                Wait-Pump 500
                Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
            }
            Write-Output "$app $theme"
        }
    }
} finally {
    if ($form) { $form.Close() }
    Remove-Item $lockFile -Force -ErrorAction SilentlyContinue
}
Write-Output "撮りました: $Out"
Get-Content $tsv
