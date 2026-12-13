# 関門の 1 段を回す Invoke-Step（tools\gate.ps1 が読み込む。tools\test-gate-timeout.ps1 も読み込んで確かめる）。
# 読み込む側は、先に次の 3 つを作っておく。
#   $failed       … 落ちた段の名前を入れる System.Collections.Generic.List[string]
#   $GateAppRoot  … この作業ツリーの target。段の終わりに、ここの exe から段の木の中で起動された jade-gpui.exe が
#                   残っていないかを見る
#   $GateStepDir  … 段ごとの子のスクリプトと出力（NN.ps1・NN.log）を書くフォルダー
#
# 段は子のプロセスで回し、上限（-TimeoutSec。環境変数 JADE_GATE_TIMEOUT_SEC があれば、すべての段をその秒数にする）を
# 超えたら、子を木ごと止める。2026-12-12 の 21:06 に、関門 ① が道具のテストの段で固まり、jade-gpui.exe を 4 つ残したまま、
# 3 時間以上ほかの会話の関門を止めた。上限が無く、どの段で固まったかも出なかった。

$GateStepIndex = 0

# 子に渡せない、PowerShell が自分で持つ変数
$GateStepAutoVars = @('_', 'PSItem', 'args', 'input', 'this', 'true', 'false', 'null', 'LASTEXITCODE', 'Matches',
    'ErrorActionPreference', 'MyInvocation', 'PSScriptRoot', 'PSCommandPath', 'PSBoundParameters', 'PWD', 'HOME', 'PID',
    'Host', 'foreach', 'switch', 'Error', 'ExecutionContext')

# PowerShell の 1 重引用符の文字列にする（‘ ’ なども引用符として読まれるので、重ねる）
function ConvertTo-StepLiteral([string]$Text) {
    "'" + ($Text -replace "(['‘’‚‛])", '$1$1') + "'"
}

# 段の中身を、子のプロセスで回せる 1 つのスクリプトにする。中身が呼ぶ関数（その先で呼ぶ関数も）の定義と、
# 中身と関数が使う外の変数（文字列・数・真偽と、文字列の並び）の値を前に書く。渡せない型の変数を使っていれば止まる
function New-StepScript([scriptblock]$Body, [string]$Log) {
    $asts = New-Object System.Collections.Generic.List[System.Management.Automation.Language.Ast]
    $asts.Add($Body.Ast)
    $funcs = [ordered]@{}
    for ($i = 0; $i -lt $asts.Count; $i++) {
        foreach ($c in $asts[$i].FindAll({ $args[0] -is [System.Management.Automation.Language.CommandAst] }, $true)) {
            $n = $c.GetCommandName()
            if (-not $n -or $funcs.Contains($n)) { continue }
            $f = Get-Command $n -CommandType Function -ErrorAction SilentlyContinue
            if ($f) {
                $funcs[$n] = $f.Definition
                $asts.Add($f.ScriptBlock.Ast)
            }
        }
    }
    $vars = [ordered]@{}
    foreach ($a in $asts) {
        foreach ($v in $a.FindAll({ $args[0] -is [System.Management.Automation.Language.VariableExpressionAst] }, $true)) {
            # $env:X は子が受け継ぐ。$global:X などの付いた物は渡さない
            if (-not $v.VariablePath.IsUnqualified) { continue }
            $n = $v.VariablePath.UserPath
            if ($vars.Contains($n) -or $GateStepAutoVars -contains $n) { continue }
            $sv = Get-Variable -Name $n -Scope Script -ErrorAction SilentlyContinue
            if (-not $sv) { continue }
            $val = $sv.Value
            if ($null -eq $val) {
                $vars[$n] = '$null'
            } elseif ($val -is [string]) {
                $vars[$n] = ConvertTo-StepLiteral $val
            } elseif ($val -is [bool] -or $val -is [switch]) {
                $vars[$n] = if ($val) { '$true' } else { '$false' }
            } elseif ($val -is [int] -or $val -is [long] -or $val -is [double]) {
                $vars[$n] = [string]$val
            } elseif ($val -is [array] -and -not @($val | Where-Object { $_ -isnot [string] }).Count) {
                $vars[$n] = '@(' + (@($val | ForEach-Object { ConvertTo-StepLiteral $_ }) -join ', ') + ')'
            } else {
                throw "段の中で使う変数 `$$n（$($val.GetType().FullName)）は、子のプロセスに渡せない。文字列にしてから使う"
            }
        }
    }
    $lines = New-Object System.Collections.Generic.List[string]
    # 窓は親と別なので、コマンドの出力を読む文字コードを親に合わせる
    $lines.Add("[Console]::OutputEncoding = [Text.Encoding]::GetEncoding($([Console]::OutputEncoding.CodePage))")
    $lines.Add("`$ErrorActionPreference = 'Continue'")
    $lines.Add('Set-Location -LiteralPath ' + (ConvertTo-StepLiteral (Get-Location).Path))
    foreach ($k in $vars.Keys) { $lines.Add("`$$k = $($vars[$k])") }
    foreach ($k in $funcs.Keys) { $lines.Add("function $k {`n$($funcs[$k])`n}") }
    # 出力は 1 行ずつ足して閉じる（時間切れで止めても、それまでの行が残る）。合否は、今までどおり
    # 「例外が出ず、最後の終了コードが 0」で決める
    $lines.Add('$__log = ' + (ConvertTo-StepLiteral $Log))
    $run = @'
$__utf8 = New-Object Text.UTF8Encoding $false
$__ok = $true
$global:LASTEXITCODE = 0
try {
    & {
__BODY__
    } 2>&1 | ForEach-Object { [IO.File]::AppendAllText($__log, "$_`r`n", $__utf8) }
    if ($LASTEXITCODE -ne 0) { $__ok = $false }
} catch {
    [IO.File]::AppendAllText($__log, "$_`r`n", $__utf8)
    $__ok = $false
}
if ($__ok) { exit 0 } else { exit 1 }
'@
    $lines.Add($run.Replace('__BODY__', $Body.ToString()))
    $lines -join "`r`n"
}

# この作業ツリーの target の exe から起動された jade-gpui.exe。ほかの作業ツリーの物は、実行ファイルのパスで外す
function Get-GateApp {
    $root = $GateAppRoot.TrimEnd('\') + '\'
    foreach ($p in @(Get-Process -Name 'jade-gpui' -ErrorAction SilentlyContinue)) {
        $path = try { $p.Path } catch { $null }
        if ($path -and $path.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) {
            [pscustomobject]@{ Id = $p.Id; Path = $path }
        }
    }
}

# 段の木（段の子のプロセスと、その子孫）の PID と生まれた時刻を、$Tree に足す。親の PID が $Tree にいて、親より後に
# 生まれた物を、足す物が無くなるまでたどる。親が先に終わっても、子は親の PID を持ったままなので、残った物も拾える。
# 同じ PID で生まれた時刻が違う物は、番号を使い回された別のプロセスなので、木から外す（その子を段の物と見ない）。
# 段の外のプロセス（同じ作業ツリーの drive.ps1・手で回す E2E）が起動した物は、親が木の外なので入らない
function Update-StepTree([hashtable]$Tree) {
    $procs = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, CreationDate)
    $slack = [TimeSpan]::FromSeconds(1)
    foreach ($q in $procs) {
        $id = [int]$q.ProcessId
        if ($Tree.ContainsKey($id) -and [Math]::Abs(($q.CreationDate - $Tree[$id]).TotalSeconds) -gt 1) { $Tree.Remove($id) }
    }
    do {
        $added = $false
        foreach ($q in $procs) {
            $id = [int]$q.ProcessId
            $parent = [int]$q.ParentProcessId
            if (-not $Tree.ContainsKey($id) -and $Tree.ContainsKey($parent) -and $q.CreationDate -ge ($Tree[$parent] - $slack)) {
                $Tree[$id] = $q.CreationDate
                $added = $true
            }
        }
    } while ($added)
}

# 1 段を回し、終了コードで合否を出す。落ちたら、出力の最後の 30 行を見せる。
# 上限を超えたら子を木ごと止めて「時間切れ」で落とす。段の終わりに、段の木の中で起動されて残った
# この作業ツリーの jade-gpui.exe があれば止め、PID を出して落とす（段の前から動いていた物・段の外で起動された物には触らない）
function Invoke-Step([string]$Name, [scriptblock]$Body, [int]$TimeoutSec = 300) {
    if ($env:JADE_GATE_TIMEOUT_SEC) { $TimeoutSec = [int]$env:JADE_GATE_TIMEOUT_SEC }
    $start = Get-Date
    $script:GateStepIndex++
    New-Item -ItemType Directory -Force $GateStepDir | Out-Null
    $base = Join-Path $GateStepDir ('{0:D2}' -f $script:GateStepIndex)
    $log = "$base.log"
    $file = "$base.ps1"
    if (Test-Path -LiteralPath $log) { Remove-Item -LiteralPath $log -Force }
    $ok = $true
    $timedOut = $false
    $notes = New-Object System.Collections.Generic.List[string]
    $p = $null
    $stdout = $null
    $stderr = $null
    $tree = @{}
    try {
        # PowerShell 5.1 は、BOM の無い .ps1 を日本語として読まない
        Set-Content -LiteralPath $file -Encoding UTF8 -Value (New-StepScript $Body $log)
        $psi = New-Object Diagnostics.ProcessStartInfo 'powershell.exe'
        $psi.Arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$file`""
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        # 子のスクリプトが読めないなど、段の出力のファイルに書く前の失敗を拾う
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        $psi.StandardOutputEncoding = [Console]::OutputEncoding
        $psi.StandardErrorEncoding = [Console]::OutputEncoding
        $p = [Diagnostics.Process]::Start($psi)
        $stdout = $p.StandardOutput.ReadToEndAsync()
        $stderr = $p.StandardError.ReadToEndAsync()
        $tree[$p.Id] = $p.StartTime
        # 上限まで、3 秒ごとに段の木を集めながら待つ（一覧を取るのは 1 回 0.2 秒ほど。3 秒より短く生きて孫を残した物は拾えない）
        $deadline = $p.StartTime.AddSeconds($TimeoutSec)
        while (-not $p.WaitForExit(3000)) {
            Update-StepTree $tree
            if ((Get-Date) -ge $deadline) {
                $timedOut = $true
                $ok = $false
                & taskkill /T /F /PID $p.Id 2>&1 | Out-Null
                $null = $p.WaitForExit(10000)
                break
            }
        }
        if (-not $timedOut -and $p.ExitCode -ne 0) { $ok = $false }
        # 段が終わる前に起動して、親が先に終わった物を拾う
        Update-StepTree $tree
    } catch {
        $notes.Add("$_")
        $ok = $false
        # 見張りの途中で投げても、子を動かしたままにしない
        if ($p -and -not $p.HasExited) {
            & taskkill /T /F /PID $p.Id 2>&1 | Out-Null
            $null = $p.WaitForExit(10000)
        }
    }
    foreach ($app in @(Get-GateApp | Where-Object { $tree.ContainsKey($_.Id) })) {
        & taskkill /T /F /PID $app.Id 2>&1 | Out-Null
        $notes.Add("段「$Name」が残した jade-gpui.exe（PID $($app.Id)、$($app.Path)）を止めた")
        $ok = $false
    }
    $out = New-Object System.Collections.Generic.List[string]
    if (Test-Path -LiteralPath $log) {
        foreach ($l in [IO.File]::ReadAllLines($log, [Text.Encoding]::UTF8)) { $out.Add($l) }
    }
    # 段が残した子の子が出力をつかんだままでも、待ち続けない
    foreach ($t in $stdout, $stderr) {
        if ($t -and $t.Wait(5000) -and $t.Result) { foreach ($l in ($t.Result.TrimEnd() -split "`r?`n")) { $out.Add($l) } }
    }
    foreach ($l in $notes) { $out.Add($l) }
    $sec = [int]((Get-Date) - $start).TotalSeconds
    if ($ok) {
        Write-Output "OK  $Name（$sec 秒）"
    } else {
        if ($timedOut) { Write-Output "NG  $Name（時間切れ $TimeoutSec 秒）" } else { Write-Output "NG  $Name（$sec 秒）" }
        $out | Select-Object -Last 30 | ForEach-Object { Write-Output "    $_" }
        $failed.Add($Name)
    }
}
