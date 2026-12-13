# 関門の 1 段（tools\gate-step.ps1 の Invoke-Step）が、固まった段を上限で止め、段が残したアプリを止めることを確かめる（画面は操作しない）。
#   powershell -NoProfile -File tools\test-gate-timeout.ps1    … 通れば終了コード 0、落ちれば 1
# 2026-12-12 の 21:06 に、ある作業ツリーの関門 ① が道具のテストの段で固まり、jade-gpui.exe を 4 つ残したまま、
# 3 時間以上ほかの会話の関門を止めた。Invoke-Step に時間の上限が無く、どの段で固まったかも出なかった。
#
# 場面ごとに、このファイルを子のプロセス（-Scenario）で回す。子は Invoke-Step を読み込んで段を回し、その出力を返す。
# 子が固まっても、この親は 60 秒で子を木ごと止めて「上限で止まらなかった」と落ちる。
# jade-gpui.exe の代わりは、写した ping.exe（しばらく待つだけ）。「この作業ツリーの target」の代わりに、一時フォルダーの app を見させる
param([string]$Scenario)
$ErrorActionPreference = 'Stop'

if ($Scenario) {
    # 親が出力を UTF-8 で読む。子の窓は親と別なので、ここで変えても親の窓のコードページは変わらない
    [Console]::OutputEncoding = [Text.Encoding]::UTF8
    $tmp = $env:JADE_GATE_TEST_DIR
    $failed = New-Object System.Collections.Generic.List[string]
    . (Join-Path $PSScriptRoot 'gate-step.ps1')
    # この作業ツリーの target の代わりと、段の出力を書く所
    $GateAppRoot = Join-Path $tmp 'app'
    $GateStepDir = Join-Path $tmp 'steps'
    switch ($Scenario) {
        'hang' {
            # 子の子（node）が回り続ける段。上限は環境変数で 3 秒にする
            $env:JADE_GATE_TIMEOUT_SEC = '3'
            Invoke-Step '止まらない段' {
                '途中の行'
                & node -e "require('fs').writeFileSync(require('path').join(process.env.JADE_GATE_TEST_DIR,'hang.pid'),String(process.pid));setInterval(()=>{},1000)"
            }
        }
        'leftover' {
            # 段そのものは終了コード 0 で終わるが、この作業ツリーの jade-gpui.exe を残す
            Invoke-Step 'アプリを残す段' {
                $p = Start-Process (Join-Path $GateAppRoot 'jade-gpui.exe') -ArgumentList '-n', '60', '127.0.0.1' -WindowStyle Hidden -PassThru
                Set-Content (Join-Path $tmp 'left.pid') $p.Id
                'アプリを起動した'
            }
        }
        'normal' {
            # 段の外の変数（文字列と文字列の並び）を段の中で使い、日本語の出力が化けずに返ること
            $word = '日本語の行'
            $list = @('a', 'b')
            Invoke-Step '通る段' { $word; & cmd /c exit 0 }
            Invoke-Step '落ちる段' { $word; $list -join '+'; & cmd /c exit 3 }
        }
        'outside' {
            # 段の途中に、段の外のプロセス（drive.ps1 の代わり）が、この作業ツリーの jade-gpui.exe を起動する。段はそれを待って終わる
            Invoke-Step '外から起動される段' {
                Set-Content (Join-Path $tmp 'step-started') 1
                $deadline = (Get-Date).AddSeconds(20)
                while (-not (Test-Path (Join-Path $tmp 'outside.pid')) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 100 }
                Start-Sleep -Seconds 1
                '外の起動を待った'
            }
        }
        'badvar' {
            # 子のプロセスに値を渡せない変数（ファイルの情報）を段の中で使うと、黙って $null にせず、変数の名前を出して落ちる
            $item = Get-Item $PSCommandPath
            Invoke-Step '渡せない変数の段' { $item.Name }
        }
    }
    Write-Output ('落ちた段の一覧=' + ($failed -join ','))
    exit 0
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) ('jade-gate-timeout-test-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
foreach ($dir in 'app', 'other') {
    New-Item -ItemType Directory -Force (Join-Path $tmp $dir) | Out-Null
    Copy-Item (Join-Path $env:SystemRoot 'System32\PING.EXE') (Join-Path $tmp "$dir\jade-gpui.exe")
}
$started = New-Object System.Collections.Generic.List[int]

$failedCases = 0
function Test-Case($name, [scriptblock]$check) {
    try {
        & $check
        Write-Output "OK  $name"
    } catch {
        Write-Output "NG  $name : $($_.Exception.Message)"
        $script:failedCases++
    }
}

function Test-Alive([int]$id) { [bool](Get-Process -Id $id -ErrorAction SilentlyContinue) }

function Start-Dummy([string]$dir) {
    $p = Start-Process (Join-Path $tmp "$dir\jade-gpui.exe") -ArgumentList '-n', '120', '127.0.0.1' -WindowStyle Hidden -PassThru
    $started.Add($p.Id)
    $p
}

# 場面を子のプロセスで回し、（時間切れか, 秒, 出力の行）を返す。60 秒で終わらなければ、子を木ごと止める
function Invoke-Scenario([string]$name) {
    $psi = New-Object Diagnostics.ProcessStartInfo 'powershell.exe'
    $psi.Arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Scenario $name"
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
    $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    $psi.EnvironmentVariables['JADE_GATE_TEST_DIR'] = $tmp
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $p = [Diagnostics.Process]::Start($psi)
    $out = $p.StandardOutput.ReadToEndAsync()
    $err = $p.StandardError.ReadToEndAsync()
    $timedOut = -not $p.WaitForExit(60000)
    if ($timedOut) {
        & taskkill /T /F /PID $p.Id 2>&1 | Out-Null
        $null = $p.WaitForExit(10000)
    }
    $text = ''
    if ($out.Wait(10000)) { $text += $out.Result }
    if ($err.Wait(10000)) { $text += $err.Result }
    [pscustomobject]@{ TimedOut = $timedOut; Sec = $sw.Elapsed.TotalSeconds; Lines = @($text -split "`r?`n") }
}

function Assert-Line($r, [string]$pattern, [string]$what) {
    if (-not ($r.Lines | Where-Object { $_ -match $pattern })) { throw "$what が出ていない。出力: $($r.Lines -join ' | ')" }
}

try {
    Test-Case '固まった段を上限で止め、「時間切れ」と最後の行を出して落とし、子の子も残さない' {
        $r = Invoke-Scenario 'hang'
        if ($r.TimedOut) { throw "段が上限（3 秒）で止まらなかった（60 秒待って止めた）。出力: $($r.Lines -join ' | ')" }
        Assert-Line $r '^NG  止まらない段（時間切れ 3 秒）$' '「NG  止まらない段（時間切れ 3 秒）」'
        Assert-Line $r '^    途中の行$' '固まる前の出力の行'
        Assert-Line $r '^落ちた段の一覧=止まらない段$' '落ちた段の数え'
        $pidFile = Join-Path $tmp 'hang.pid'
        if (-not (Test-Path $pidFile)) { throw '回り続ける node が起動していない' }
        $nodePid = [int](Get-Content $pidFile)
        $started.Add($nodePid)
        if (Test-Alive $nodePid) { throw "回り続ける node（PID $nodePid）が残った" }
    }

    Test-Case '段が残した、この作業ツリーの jade-gpui.exe を止め、PID と段の名前を出して落とす。ほかの物には触らない' {
        # ほかの作業ツリーの jade-gpui.exe と、段の前から動いていたこの作業ツリーの jade-gpui.exe
        $other = Start-Dummy 'other'
        $before = Start-Dummy 'app'
        $r = Invoke-Scenario 'leftover'
        if ($r.TimedOut) { throw "段が終わらなかった。出力: $($r.Lines -join ' | ')" }
        $pidFile = Join-Path $tmp 'left.pid'
        if (-not (Test-Path $pidFile)) { throw "段が jade-gpui.exe を起動していない。出力: $($r.Lines -join ' | ')" }
        $leftPid = [int](Get-Content $pidFile)
        $started.Add($leftPid)
        Assert-Line $r '^NG  アプリを残す段（' '「NG  アプリを残す段」'
        Assert-Line $r "アプリを残す段.*PID $leftPid|PID $leftPid.*アプリを残す段" '残った PID と段の名前'
        Assert-Line $r '^落ちた段の一覧=アプリを残す段$' '落ちた段の数え'
        if (Test-Alive $leftPid) { throw "段が残した jade-gpui.exe（PID $leftPid）が止まっていない" }
        if (-not (Test-Alive $other.Id)) { throw "ほかの作業ツリーの jade-gpui.exe（PID $($other.Id)）を止めた" }
        if (-not (Test-Alive $before.Id)) { throw "段の前から動いていた jade-gpui.exe（PID $($before.Id)）を止めた" }
    }

    Test-Case '段の途中に、段の外のプロセスが起動した、この作業ツリーの jade-gpui.exe は止めず、段は OK のまま' {
        # drive.ps1 の代わり: 段が始まったのを見てから、この作業ツリーの jade-gpui.exe を起動する（段の木の外）
        $launcher = @"
`$deadline = (Get-Date).AddSeconds(30)
while (-not (Test-Path '$tmp\step-started') -and (Get-Date) -lt `$deadline) { Start-Sleep -Milliseconds 100 }
`$p = Start-Process '$tmp\app\jade-gpui.exe' -ArgumentList '-n', '120', '127.0.0.1' -WindowStyle Hidden -PassThru
Set-Content '$tmp\outside.pid' `$p.Id
"@
        $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($launcher))
        $l = Start-Process powershell -ArgumentList '-NoProfile', '-EncodedCommand', $encoded -WindowStyle Hidden -PassThru
        $started.Add($l.Id)
        $r = Invoke-Scenario 'outside'
        if ($r.TimedOut) { throw "段が終わらなかった。出力: $($r.Lines -join ' | ')" }
        $pidFile = Join-Path $tmp 'outside.pid'
        if (-not (Test-Path $pidFile)) { throw "段の外のプロセスが jade-gpui.exe を起動していない。出力: $($r.Lines -join ' | ')" }
        $outsidePid = [int](Get-Content $pidFile)
        $started.Add($outsidePid)
        Assert-Line $r '^OK  外から起動される段（\d+ 秒）$' '「OK  外から起動される段（N 秒）」'
        Assert-Line $r '^落ちた段の一覧=$' '落ちた段が無いこと'
        if (-not (Test-Alive $outsidePid)) { throw "段の外のプロセスが起動した jade-gpui.exe（PID $outsidePid）を止めた" }
    }

    Test-Case 'ふつうの段の出力（OK 行・秒数・落ちた段の最後の行）と終了コードの扱いは今までどおり' {
        $r = Invoke-Scenario 'normal'
        if ($r.TimedOut) { throw "段が終わらなかった。出力: $($r.Lines -join ' | ')" }
        Assert-Line $r '^OK  通る段（\d+ 秒）$' '「OK  通る段（N 秒）」'
        Assert-Line $r '^NG  落ちる段（\d+ 秒）$' '「NG  落ちる段（N 秒）」'
        Assert-Line $r '^    日本語の行$' '落ちた段の日本語の出力'
        Assert-Line $r '^    a\+b$' '段の外の文字列の並びを使った出力'
        Assert-Line $r '^落ちた段の一覧=落ちる段$' '落ちた段の数え'
        if (@($r.Lines | Where-Object { $_ -match '^NG  ' }).Count -ne 1) { throw "落ちた段が 1 つでない。出力: $($r.Lines -join ' | ')" }
    }

    Test-Case '段の中で、子のプロセスに渡せない変数を使うと、変数の名前を出して落とす' {
        $r = Invoke-Scenario 'badvar'
        if ($r.TimedOut) { throw "段が終わらなかった。出力: $($r.Lines -join ' | ')" }
        Assert-Line $r '^NG  渡せない変数の段（' '「NG  渡せない変数の段」'
        Assert-Line $r '\$item（System\.IO\.FileInfo）' '渡せない変数の名前と型'
        Assert-Line $r '^落ちた段の一覧=渡せない変数の段$' '落ちた段の数え'
    }
} finally {
    foreach ($id in $started) { if (Test-Alive $id) { & taskkill /T /F /PID $id 2>&1 | Out-Null } }
    foreach ($id in $started) { $p = Get-Process -Id $id -ErrorAction SilentlyContinue; if ($p) { $null = $p.WaitForExit(5000) } }
    Remove-Item -Recurse -Force $tmp
}

if ($failedCases) { exit 1 }
exit 0
