<#
W0 の数を測り直すための台本（使い捨て）。

  .\measure.ps1 -Runs 5     窓を出さずに 5 回起動し、起動と描画の時間を out\runs\ に集める（画面を使わない）
  .\measure.ps1 -Window     窓を出し、WebView2 のメモリを測って窓の画像を撮る（画面の鍵を取る）

前提: cargo build --release を済ませておく。Electron 版が C:\projects\Jade にある（別の場所なら JADE_ELECTRON_DIR）。
#>
param([int]$Runs = 0, [switch]$Window)
$ErrorActionPreference = 'Stop'

$here = $PSScriptRoot
$exe = Join-Path $here 'target\release\webview-render.exe'
$out = Join-Path $here 'out'
if (-not (Test-Path $exe)) { throw "先に cargo build --release をしてください（$exe が無い）" }

# ---------- 窓を出さずに何度も測る ----------
if ($Runs -gt 0) {
    $dir = Join-Path $out 'runs'
    New-Item -ItemType Directory -Force $dir | Out-Null
    for ($i = 1; $i -le $Runs; $i++) {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $p = Start-Process $exe -ArgumentList '--no-window' -PassThru -WindowStyle Hidden -Wait
        $sw.Stop()
        if ($p.ExitCode -ne 0) { throw "$i 回目が失敗しました（終了コード $($p.ExitCode)）" }
        Copy-Item (Join-Path $out 'metrics.json') (Join-Path $dir "metrics-$i.json") -Force
        $m = Get-Content (Join-Path $out 'metrics.json') -Raw -Encoding UTF8 | ConvertFrom-Json
        '{0}: 起動 {1:N0}ms（環境 {2:N0} + コントローラー {3:N0} + ページ {4:N0} + 読み込み {5:N0}）/ プロセス全体 {6:N0}ms' -f $i,
            $m.startup.total_ms, $m.startup.env_ms, $m.startup.controller_ms, $m.startup.navigate_ms, $m.startup.ready_ms, $sw.Elapsed.TotalMilliseconds
    }
}

if (-not $Window) { return }

# ---------- 窓を出してメモリと画像 ----------
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class SpikeWin {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, int data, UIntPtr extra);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
'@
[void][SpikeWin]::SetProcessDPIAware()

# 画面の鍵（verify スキルの drive.ps1 と同じ決まり: { repo, pid, at }、CreateNew で 1 つだけ取れる）
$repo = (Resolve-Path (Join-Path $here '..\..')).Path
$lockFile = Join-Path $env:TEMP 'jade-verify-screen.lock'
function Read-Lock { try { Get-Content $lockFile -Raw -Encoding UTF8 -ErrorAction Stop | ConvertFrom-Json } catch { $null } }
function Write-Lock($procId) { @{ repo = $repo; pid = $procId; at = (Get-Date).ToString('o') } | ConvertTo-Json | Set-Content $lockFile -Encoding UTF8 }
function Test-LockStale($lock) {
    if (-not $lock) { return $true }
    if ([int]$lock.pid -ne 0) { return -not (Get-Process -Id ([int]$lock.pid) -ErrorAction SilentlyContinue) }
    ((Get-Date) - [datetime]$lock.at).TotalSeconds -gt 120
}
function Get-ScreenLock {
    $deadline = (Get-Date).AddMinutes(30)
    while ($true) {
        try {
            $fs = [IO.File]::Open($lockFile, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write); $fs.Close()
            Write-Lock 0
            return
        } catch [IO.IOException] {
            $lock = Read-Lock
            if (Test-LockStale $lock) { Remove-Item $lockFile -Force -ErrorAction SilentlyContinue; continue }
            if ((Get-Date) -gt $deadline) { throw "30 分待っても画面の鍵が空きません（$($lock.repo)）" }
            Write-Output "画面を別の作業ツリーが使っています（$($lock.repo)）。待ちます"
            Start-Sleep -Seconds 10
        }
    }
}
function Remove-ScreenLock { $l = Read-Lock; if ($l -and $l.repo -eq $repo) { Remove-Item $lockFile -Force -ErrorAction SilentlyContinue } }

# プロセスの子孫（msedgewebview2.exe など）
function Get-Tree([int]$rootId) {
    $all = Get-CimInstance Win32_Process
    $ids = @($rootId)
    $found = $true
    while ($found) {
        $found = $false
        foreach ($p in $all) {
            if ($ids -contains [int]$p.ParentProcessId -and -not ($ids -contains [int]$p.ProcessId)) { $ids += [int]$p.ProcessId; $found = $true }
        }
    }
    $ids
}

function Save-Shot($h, $path) {
    [SpikeWin]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero); [SpikeWin]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero)
    [void][SpikeWin]::ShowWindow($h, 9); [void][SpikeWin]::SetForegroundWindow($h)
    Start-Sleep -Milliseconds 500
    $r = New-Object SpikeWin+RECT
    [void][SpikeWin]::GetWindowRect($h, [ref]$r)
    $bmp = New-Object Drawing.Bitmap ($r.Right - $r.Left), ($r.Bottom - $r.Top)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
    $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
    $r
}

$evidence = Join-Path $out 'evidence'
New-Item -ItemType Directory -Force $evidence | Out-Null
$metrics = Join-Path $out 'metrics.json'
Get-ScreenLock
$p = $null
try {
    $started = Get-Date
    $p = Start-Process $exe -PassThru
    Write-Lock $p.Id
    # 描き終わる（metrics.json が書かれる）まで待つ
    for ($i = 0; $i -lt 240; $i++) {
        Start-Sleep -Milliseconds 500
        if ($p.HasExited) { throw "途中で終わりました（終了コード $($p.ExitCode)）" }
        if ((Test-Path $metrics) -and (Get-Item $metrics).LastWriteTime -gt $started) { break }
    }
    Start-Sleep -Seconds 3   # 窓が結果を描き、WebView2 が落ち着くのを待つ

    $tree = Get-Tree $p.Id
    $rows = foreach ($id in $tree) {
        $q = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($q) {
            $cmd = (Get-CimInstance Win32_Process -Filter "ProcessId=$id").CommandLine
            $type = if ($cmd -match '--type=([a-z-]+)') { $Matches[1] } elseif ($q.ProcessName -eq 'msedgewebview2') { 'browser' } else { 'app' }
            [pscustomobject]@{ pid = $id; name = $q.ProcessName; type = $type; ws_mb = [math]::Round($q.WorkingSet64 / 1MB, 1); private_mb = [math]::Round($q.PrivateMemorySize64 / 1MB, 1) }
        }
    }
    $rows | Format-Table -AutoSize | Out-String | Write-Output
    $wv = $rows | Where-Object name -eq 'msedgewebview2'
    $app = $rows | Where-Object name -eq 'webview-render'
    $mem = [pscustomobject]@{
        webview2_processes = @($wv).Count
        webview2_ws_mb = [math]::Round(($wv | Measure-Object ws_mb -Sum).Sum, 1)
        webview2_private_mb = [math]::Round(($wv | Measure-Object private_mb -Sum).Sum, 1)
        app_ws_mb = $app.ws_mb
        app_private_mb = $app.private_mb
        processes = $rows
    }
    $mem | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $out 'memory.json') -Encoding UTF8
    "WebView2: {0} プロセス、ワーキングセット合計 {1} MB、プライベート合計 {2} MB / アプリ本体: WS {3} MB、プライベート {4} MB" -f $mem.webview2_processes, $mem.webview2_ws_mb, $mem.webview2_private_mb, $mem.app_ws_mb, $mem.app_private_mb

    $p.Refresh()
    $h = $p.MainWindowHandle
    $r = Save-Shot $h (Join-Path $evidence 'window-top.png')
    # 下へ送って、残りの行と数を撮る
    [void][SpikeWin]::SetCursorPos([int](($r.Left + $r.Right) / 2), [int](($r.Top + $r.Bottom) / 2))
    for ($k = 0; $k -lt 15; $k++) { [SpikeWin]::mouse_event(0x0800, 0, 0, -120, [UIntPtr]::Zero); Start-Sleep -Milliseconds 30 }
    Start-Sleep -Milliseconds 500
    [void](Save-Shot $h (Join-Path $evidence 'window-bottom.png'))
    "画像: $evidence"
} finally {
    if ($p -and -not $p.HasExited) {
        # 窓を閉じる。WebView2 の子プロセスも残さない
        $tree = Get-Tree $p.Id
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        foreach ($id in $tree) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
    }
    Remove-ScreenLock
}
