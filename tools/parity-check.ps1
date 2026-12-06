# Electron 版 Jade の変更のうち、PARITY.md と照らし合わせが要るものを出す。
#   1. Electron 版の renderer/*.js・main/*.js のうち、PARITY.md・implementation-plan.md・parity-sources.tsv の
#      どれにも出てこないファイル
#   2. parity-sources.tsv の機能名のうち、PARITY.md の行に無いもの（「基盤」「−」で始まるものは除く）
#   3. PARITY.md の「最後に照らし合わせた Electron 版のコミット」より後の、Electron 版のコミット
# どれかが 1 件でもあれば、終了コードを 1 にする。
#
# 使い方: powershell -File tools\parity-check.ps1 [-JadeDir <Electron 版の場所>] [-Parity <PARITY.md の場所>]
param(
    [string]$JadeDir = $(if ($env:JADE_DIR) { $env:JADE_DIR } else { 'C:\projects\Jade' }),
    [string]$Parity = (Join-Path (Split-Path $PSScriptRoot -Parent) 'docs\PARITY.md')
)
$ErrorActionPreference = 'Stop'

$docs = Join-Path (Split-Path $PSScriptRoot -Parent) 'docs'
$plan = Join-Path $docs 'implementation-plan.md'
$sources = Join-Path $docs 'parity-sources.tsv'
foreach ($p in @($Parity, $plan, $sources, (Join-Path $JadeDir 'renderer'))) {
    if (-not (Test-Path $p)) { Write-Error "見つかりません: $p" }
}

$parityText = [IO.File]::ReadAllText($Parity)
$planText = [IO.File]::ReadAllText($plan)
# 1 行目は見出しなので飛ばす
$mapped = @{}
[IO.File]::ReadAllLines($sources) | Select-Object -Skip 1 | Where-Object { $_ -ne '' } | ForEach-Object {
    $cols = $_ -split "`t", 2
    $mapped[$cols[0]] = $cols[1]
}
# PARITY.md の行の名前（表の 1 列目）
$rowNames = @{}
foreach ($m in [regex]::Matches($parityText, '(?m)^\| (.+?) \| (済|一部|未|−) \|')) {
    $rowNames[$m.Groups[1].Value] = $true
}

$problems = 0

$files = foreach ($dir in @('renderer', 'main')) {
    Get-ChildItem (Join-Path $JadeDir $dir) -Filter *.js | ForEach-Object { "$dir/$($_.Name)" }
}
foreach ($rel in $files) {
    $name = Split-Path $rel -Leaf
    $covered = $parityText.Contains($name) -or $planText.Contains($name) -or $mapped.ContainsKey($rel)
    if (-not $covered) {
        Write-Output "照らし合わせが要るファイル: $rel"
        $problems++
    }
}

foreach ($rel in $mapped.Keys) {
    $feature = $mapped[$rel]
    if (-not ($files -contains $rel)) {
        Write-Output "parity-sources.tsv にあるが Electron 版に無いファイル: $rel"
        $problems++
    }
    elseif (-not ($feature.StartsWith('基盤') -or $feature.StartsWith('−') -or $rowNames.ContainsKey($feature))) {
        Write-Output "parity-sources.tsv の機能名が PARITY.md の行に無い: $rel → $feature"
        $problems++
    }
}

$marker = [regex]::Match($parityText, '最後に照らし合わせた Electron 版のコミット: `([0-9a-f]{7,40})`')
if (-not $marker.Success) {
    Write-Output 'PARITY.md に「最後に照らし合わせた Electron 版のコミット: `<sha>`」がありません'
    $problems++
}
else {
    $sha = $marker.Groups[1].Value
    $commits = & git -C $JadeDir log --oneline "$sha..HEAD"
    if ($LASTEXITCODE -ne 0) { Write-Error "Electron 版のコミットを読めません: $sha" }
    foreach ($c in $commits) {
        Write-Output "照らし合わせが要るコミット: $c"
        $problems++
    }
}

if ($problems -eq 0) {
    Write-Output '照らし合わせが要るものはありません'
    exit 0
}
Write-Output "照らし合わせが要るもの: $problems 件"
exit 1
