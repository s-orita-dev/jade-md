# run.ps1 の 2 回分の出力を、アプリごと・組ごとに比べ、撮り直しで同じ状態が撮れたかを表にする。
#
#   powershell -NoProfile -File tools\visual\same.ps1 -A .audit\visual\<1 回目> -B .audit\visual\<2 回目>
#
# 出力: <B>\same\<組>-<アプリ>\（compose.ps1 の side・diff・summary.tsv）と、全部をまとめた <B>\same\summary.tsv。
# jade-gpui の下の帯の「読み込み N ms」は撮るたびに変わり、約 0.2% の画素が違う。割合が -Limit 以下なら同じ状態とみなす（既定 0.005 = 0.5%）。
# 並びが入れ替わる・よその文字が入る、などの違いは 0.6% 以上になった（2026-11-28 の run-1 と run-2）。
param(
    [Parameter(Mandatory = $true)][string]$A,
    [Parameter(Mandatory = $true)][string]$B,
    [double]$Limit = 0.005
)
$ErrorActionPreference = 'Stop'
$outRoot = Join-Path $B 'same'
$rows = @("config`tapp`tname`tresult`tdiff_ratio`tsame_state")
$bad = 0
foreach ($cfg in Get-ChildItem $A -Directory | Where-Object { $_.Name -ne 'same' }) {
    foreach ($app in 'electron', 'gpui') {
        $left = Join-Path $cfg.FullName $app
        $right = Join-Path (Join-Path $B $cfg.Name) $app
        $out = Join-Path $outRoot "$($cfg.Name)-$app"
        if (-not (Test-Path $right)) { $rows += "$($cfg.Name)`t$app`t`t2 回目が無い`t`tno"; $bad++; continue }
        & powershell -NoProfile -File (Join-Path $PSScriptRoot 'compose.ps1') -Left $left -Right $right -Out $out -LeftLabel '1 回目' -RightLabel '2 回目' | Out-Null
        foreach ($r in Get-Content (Join-Path $out 'summary.tsv') -Encoding UTF8 | Select-Object -Skip 1) {
            $f = $r -split "`t"; $name = $f[0]; $result = $f[1]; $ratio = $f[2]
            $ok = $result -eq '同じ' -or ($result -eq '違う' -and [double]$ratio -le $Limit)
            if (-not $ok) { $bad++ }
            $rows += "$($cfg.Name)`t$app`t$name`t$result`t$ratio`t$(if ($ok) { 'yes' } else { 'no' })"
        }
    }
}
[IO.File]::WriteAllLines((Join-Path $outRoot 'summary.tsv'), [string[]]$rows, (New-Object Text.UTF8Encoding $false))
$rows | ForEach-Object { Write-Output $_ }
if ($bad) { Write-Output "同じ状態と言えないもの: $bad 件"; exit 1 }
Write-Output '全部同じ状態で撮れました'
