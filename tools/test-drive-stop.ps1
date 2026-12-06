# drive.ps1 の stop が、launch で起動した PID を、exe の名前によらず止めることを確かめる（画面は操作しない）。
#   powershell -NoProfile -File tools\test-drive-stop.ps1    … 通れば終了コード 0、落ちれば 1
# 2026-12-04、レビューの会話が -ExePath に after.exe（名前が jade-gpui.exe でない exe）を渡して起動したところ、stop が
# 名前（*jade-gpui.exe）で見て止めず、窓が残って次の launch が「起動してすぐに終わりました」で失敗した。
# 起動した PID が、そのあと別のプロセスに使い回されていたら止めない（起動した時刻で見分ける）。
# 一時の TEMP に、drive.ps1 と同じ場所の state.json を置いて、drive.ps1 を本当に呼ぶ。止める相手は、写した ping.exe
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$drive = Join-Path $repo '.claude\skills\verify\scripts\drive.ps1'
$repoKey = -join ([Security.Cryptography.MD5]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($repo.ToLowerInvariant())) |
    Select-Object -First 4 | ForEach-Object { $_.ToString('x2') })
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("jade-drive-stop-test-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
$work = Join-Path $tmp "jade-verify-$repoKey"
New-Item -ItemType Directory -Force $work | Out-Null
# 名前が jade-gpui.exe でない exe（レビューの after.exe と同じ形）。中身は、しばらく待つだけの ping
$exe = Join-Path $tmp 'after.exe'
Copy-Item (Join-Path $env:SystemRoot 'System32\PING.EXE') $exe

$failed = 0
function Test-Case($name, [scriptblock]$check) {
    try {
        & $check
        Write-Output "OK  $name"
    } catch {
        Write-Output "NG  $name : $($_.Exception.Message)"
        $script:failed++
    }
}

function Start-Dummy {
    Start-Process $exe -ArgumentList '-n', '60', '127.0.0.1' -WindowStyle Hidden -PassThru
}

# launch が書くのと同じ形の state.json を置く
function Set-State($p, [string]$path, $started) {
    $state = [ordered]@{ pid = $p.Id; vault = ''; appData = ''; evidence = $tmp; hold = $false; exe = $path; started = $started }
    [IO.File]::WriteAllText((Join-Path $work 'state.json'), ($state | ConvertTo-Json), (New-Object Text.UTF8Encoding $false))
}

# drive.ps1 を TEMP を差し替えて呼び、（終了コード, 出力の全部）を返す
function Invoke-Drive([string[]]$argv) {
    $saved = $env:TEMP
    $ErrorActionPreference = 'Continue'
    try {
        $env:TEMP = $tmp
        $out = & powershell -NoProfile -ExecutionPolicy Bypass -File $drive @argv 2>&1 | Out-String
        [pscustomobject]@{ Code = $LASTEXITCODE; Out = $out }
    } finally {
        $env:TEMP = $saved
    }
}

Test-Case 'stop は、-ExePath の exe の名前が jade-gpui.exe でなくても、launch で起動した PID を止める' {
    $p = Start-Dummy
    try {
        Set-State $p $exe $p.StartTime.ToFileTimeUtc()
        $r = Invoke-Drive @('stop')
        if ($r.Code -ne 0) { throw "stop が失敗: $($r.Out.Trim())" }
        if (-not $p.WaitForExit(5000)) { throw '起動したプロセスが残った' }
    } finally {
        if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
    }
}

Test-Case 'stop は、PID が別のプロセスに使い回されていたら（起動した時刻が違えば）止めない' {
    $p = Start-Dummy
    try {
        Set-State $p $exe ($p.StartTime.ToFileTimeUtc() - 10000000)
        $r = Invoke-Drive @('stop')
        if ($r.Code -ne 0) { throw "stop が失敗: $($r.Out.Trim())" }
        if ($p.WaitForExit(1000)) { throw '別のプロセスを止めた' }
    } finally {
        if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
    }
}

# 2026-12-04 の再レビュー: 起動した PID が、System・管理者・ほかのユーザーのプロセスに使い回されると、StartTime が読めず（null）、
#   時刻を比べる所が例外になって、Vault のコピー・state.json・画面の鍵を片付けないまま止まった。PID 4（System）で見る
Test-Case 'stop は、起動した時刻の読めないプロセス（PID 4）を止めず、例外にならずに片付ける' {
    $sys = Get-Process -Id 4
    if ($null -ne $sys.StartTime) { throw '前提: PID 4 の起動した時刻が読める（この確かめにならない）' }
    $vault = Join-Path $tmp 'Vault'
    $appData = Join-Path $tmp 'AppData'
    New-Item -ItemType Directory -Force $vault, $appData | Out-Null
    $state = [ordered]@{ pid = 4; vault = $vault; appData = $appData; evidence = $tmp; hold = $false; exe = $exe; started = 133000000000000000 }
    [IO.File]::WriteAllText((Join-Path $work 'state.json'), ($state | ConvertTo-Json), (New-Object Text.UTF8Encoding $false))
    # 画面の鍵（drive.ps1 の Write-Lock と同じ形。repo が同じなら stop が返す）
    $lock = Join-Path $tmp 'jade-verify-screen.lock'
    $now = (Get-Date).ToString('o')
    [IO.File]::WriteAllText($lock, (@{ repo = $repo; pid = 4; at = $now; touched = $now } | ConvertTo-Json), (New-Object Text.UTF8Encoding $false))
    $r = Invoke-Drive @('stop')
    if ($r.Code -ne 0) { throw "stop が失敗: $($r.Out.Trim())" }
    if (-not (Get-Process -Id 4 -ErrorAction SilentlyContinue)) { throw 'PID 4 が無くなった' }
    $left = @((Join-Path $work 'state.json'), $vault, $appData, $lock) | Where-Object { Test-Path $_ }
    if ($left) { throw "片付いていない: $($left -join '・')" }
}

Test-Case 'launch は、state.json に起動した exe と時刻を書く' {
    $text = [IO.File]::ReadAllText($drive)
    if ($text -notmatch '\$state\.exe = ') { throw 'state.json に exe を書いていない' }
    if ($text -notmatch '\$state\.started = ') { throw 'state.json に起動した時刻を書いていない' }
}

Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
if ($failed -gt 0) {
    Write-Output "落ちた: $failed 件"
    exit 1
}
Write-Output '全部通りました'
