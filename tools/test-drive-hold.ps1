# drive.ps1 の launch -Hold（ユーザーに試してもらう窓）に、run・keys・text・click が入力を送らないことを確かめる（画面は操作しない）。
#   powershell -NoProfile -File tools\test-drive-hold.ps1    … 通れば終了コード 0、落ちれば 1
# 2026-12-02、launch が「前の launch が残っています」で失敗したのに run を続けて送り、同じ作業ツリーの drive で起動した
# ユーザーの試しの窓に Ctrl+N などが入った。印の付いた窓には送らず、理由を出して止まる。stop で印は外れる。
# 一時の TEMP に、drive.ps1 と同じ場所の state.json を置いて、drive.ps1 を本当に呼ぶ（起動はしない。PID は動いていない番号）
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$drive = Join-Path $repo '.claude\skills\verify\scripts\drive.ps1'
$repoKey = -join ([Security.Cryptography.MD5]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($repo.ToLowerInvariant())) |
    Select-Object -First 4 | ForEach-Object { $_.ToString('x2') })
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("jade-drive-hold-test-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
$work = Join-Path $tmp "jade-verify-$repoKey"
New-Item -ItemType Directory -Force $work | Out-Null
$steps = Join-Path $tmp 'steps.txt'
[IO.File]::WriteAllText($steps, "keys ^n`r`n")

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

# 印の有無を決めた state.json を置く（PID は動いていない番号。ウィンドウを探す所まで行くと「見つからない」で止まる）
function Set-State([bool]$hold) {
    $state = [ordered]@{ pid = 999999; vault = ''; appData = ''; evidence = $tmp; hold = $hold }
    [IO.File]::WriteAllText((Join-Path $work 'state.json'), ($state | ConvertTo-Json), (New-Object Text.UTF8Encoding $false))
}

# drive.ps1 を TEMP を差し替えて呼び、（終了コード, 出力の全部）を返す
function Invoke-Drive([string[]]$argv) {
    $saved = $env:TEMP
    # drive.ps1 のエラーは標準エラーに出る。Stop のままだと、ここで例外になって出力を読めない
    $ErrorActionPreference = 'Continue'
    try {
        $env:TEMP = $tmp
        $out = & powershell -NoProfile -ExecutionPolicy Bypass -File $drive @argv 2>&1 | Out-String
        [pscustomobject]@{ Code = $LASTEXITCODE; Out = $out }
    } finally {
        $env:TEMP = $saved
    }
}

$sends = @(
    @{ name = 'keys'; argv = @('keys', '^n') },
    @{ name = 'text'; argv = @('text', 'あ') },
    @{ name = 'click'; argv = @('click', '-X', '10', '-Y', '10') },
    @{ name = 'run'; argv = @('run', $steps) }
)
foreach ($s in $sends) {
    Test-Case "-Hold の窓には $($s.name) が送らず、理由を出して止まる" {
        Set-State $true
        $r = Invoke-Drive $s.argv
        if ($r.Code -eq 0) { throw '止まらなかった' }
        if ($r.Out -notmatch '試しの窓') { throw "理由が出ていない: $($r.Out.Trim())" }
    }
    Test-Case "印の無い窓なら、$($s.name) は印の理由では止まらない（ウィンドウを探しに行く）" {
        Set-State $false
        $r = Invoke-Drive $s.argv
        if ($r.Out -match '試しの窓') { throw "印が無いのに印の理由で止まった: $($r.Out.Trim())" }
    }
}

# relaunch は、窓を閉じる操作（WM_CLOSE）を送ってから起動し直す。ユーザーの試しの窓を閉じないよう、印の付いた窓では止まる
#   （印の無い窓は、本当に起動し直すので、ここでは回さない）。止まらずに起動まで進んでも Jade を出さないよう、無い exe を渡す
#   （2026-12-03、直す前にこのケースを回して、本当に Jade を起動した）
Test-Case '-Hold の窓には relaunch が閉じる操作を送らず、理由を出して止まる' {
    Set-State $true
    $r = Invoke-Drive @('relaunch', '-ExePath', (Join-Path $tmp 'no-such-jade.exe'))
    if ($r.Code -eq 0) { throw '止まらなかった' }
    if ($r.Out -notmatch '試しの窓') { throw "理由が出ていない: $($r.Out.Trim())" }
}

Test-Case 'stop で印の付いた起動を片付けられる（state.json が消える）' {
    Set-State $true
    $r = Invoke-Drive @('stop')
    if ($r.Code -ne 0) { throw "stop が失敗: $($r.Out.Trim())" }
    if (Test-Path (Join-Path $work 'state.json')) { throw 'state.json が残った' }
}

Test-Case 'launch に -Hold があり、state.json に hold を書く' {
    $text = [IO.File]::ReadAllText($drive)
    if ($text -notmatch '\[switch\]\$Hold') { throw 'launch の -Hold が無い' }
    if ($text -notmatch 'hold = \[bool\]\$Hold') { throw 'state.json に hold を書いていない' }
}

Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
if ($failed -gt 0) {
    Write-Output "落ちた: $failed 件"
    exit 1
}
Write-Output '全部通りました'
