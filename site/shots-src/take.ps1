# ホームページに載せる、Rust 版 Jade（target\release\jade-gpui.exe）の画面を撮る。
# 絵ごとに、起動の設定 ui-<名前>.json（テーマ・窓の大きさ・開くタブ）と、手順 steps-<名前>.txt（drive.ps1 run に渡す）を置く。
# 手順の最後の cshot の画像を、-Out のフォルダへ <名前>.png として写す。
#
# 画面への入力は drive.ps1 だけで行う（.claude\skills\verify\SKILL.md）。守ること:
#   - launch が「起動しました: PID」を出して、終了コード 0 で終わったときだけ run する。
#     前の launch が残っているなど、launch に失敗したときは stop しない（自分の launch ではないので）。止めて知らせる。
#   - 手順を 2 つ以上に分けた絵（steps-<名前>.2.txt …）は、次の手順を送る前に、前の手順の最後の cshot の大きさが
#     ui-<名前>.json の窓の大きさと合うかを確かめる（位置で押す手は、窓の大きさが変わると別の所を押すため）。
#   - 窓を前に出せない失敗が 2 回続いたら、画面の鍵（LogonUI）を見て、入力を送らずに止める。
#
# 使い方（リポジトリのルートで）:
#   powershell -NoProfile -File site\shots-src\take.ps1                 ここにある絵を全部撮る
#   powershell -NoProfile -File site\shots-src\take.ps1 -Names hero,vars   名前を選んで撮る
#   -Dir <フォルダ>  ui-*.json・steps-*.txt を別のフォルダから読む（高さを決めるための試し撮りなど）
#   -Out <フォルダ>  写す先（既定は site\public\shots。ページは、ここの絵をそのまま使う）
param(
    [string[]]$Names = @(),
    [string]$Dir = $PSScriptRoot,
    [string]$Out = ''
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$drive = Join-Path $repo '.claude\skills\verify\scripts\drive.ps1'
$vault = Join-Path $repo 'docs\screenshots\vault'
if (-not $Out) { $Out = Join-Path $repo 'site\public\shots' }
New-Item -ItemType Directory -Force $Out | Out-Null
Add-Type -AssemblyName System.Drawing

# drive.ps1 を呼び、出力の行と終了コードを返す。drive.ps1 は失敗を stderr に出すので、ここだけは止めずに受け取る
function Invoke-Drive([string[]]$a) {
    $prev = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $lines = & powershell -NoProfile -File $drive @a 2>&1 | ForEach-Object { "$_" }
        [pscustomobject]@{ Code = $LASTEXITCODE; Out = @($lines) }
    } finally {
        $ErrorActionPreference = $prev
    }
}

function Get-PngSize($path) {
    $img = [Drawing.Image]::FromFile($path)
    try { [pscustomobject]@{ W = $img.Width; H = $img.Height } } finally { $img.Dispose() }
}

# cshot の画像が、窓の大きさ（論理 px）を拡大率倍した物か。拡大率は幅から出し、高さが合うかを見る（四捨五入の 1px は許す）
function Assert-WindowSize($png, $win, $label) {
    $s = Get-PngSize $png
    $scale = $s.W / $win.w
    $wantH = $win.h * $scale
    if ([Math]::Abs($s.H - $wantH) -gt 1.01) {
        throw "${label}: 窓の大きさが ui-*.json と合いません（画像 $($s.W)×$($s.H)、窓 $($win.w)×$($win.h)、拡大率 $scale）。位置で押す手を送らずに止めます"
    }
    $scale
}

$uiFiles = Get-ChildItem $Dir -Filter 'ui-*.json' | Sort-Object Name
$all = $uiFiles | ForEach-Object { $_.BaseName.Substring(3) }
# -File で呼ぶと、-Names hero,vars は 1 つの文字列「hero,vars」で届く（配列にするのは -Command のときだけ）。どちらで呼んでも同じになるよう、ここで「,」で分ける
$list = if ($Names.Count) { @($Names | ForEach-Object { $_ -split ',' } | Where-Object { $_ }) } else { $all }
$frontFails = 0
$done = @()

foreach ($name in $list) {
    $ui = Join-Path $Dir "ui-$name.json"
    if (-not (Test-Path $ui)) { throw "設定がありません: $ui" }
    $win = (Get-Content $ui -Raw -Encoding UTF8 | ConvertFrom-Json).window
    # 手順は steps-<名前>.txt、続きは steps-<名前>.2.txt・.3.txt …
    $steps = @(Join-Path $Dir "steps-$name.txt")
    for ($i = 2; Test-Path (Join-Path $Dir "steps-$name.$i.txt"); $i++) { $steps += Join-Path $Dir "steps-$name.$i.txt" }
    if (-not (Test-Path $steps[0])) { throw "手順がありません: $($steps[0])" }

    $attempt = 0
    while ($true) {
        $attempt++
        $launch = Invoke-Drive @('launch', '-Vault', $vault, '-UiState', $ui)
        if ($launch.Code -ne 0 -or -not ($launch.Out -match '^起動しました: PID')) {
            throw "launch に失敗しました。stop はしていません（前の launch が自分の物とは限らないため）: $($launch.Out -join ' / ')"
        }
        $frontError = $false
        try {
            $png = $null
            foreach ($s in $steps) {
                if ($png) { [void](Assert-WindowSize $png $win "$name（$(Split-Path $s -Leaf) の前）") }
                $run = Invoke-Drive @('run', $s)
                if ($run.Code -ne 0) {
                    if ($run.Out -match '前に出せませんでした') { $frontError = $true }
                    throw "run に失敗しました（$(Split-Path $s -Leaf)）: $($run.Out -join ' / ')"
                }
                $png = $run.Out | Where-Object { $_ -match '\.png$' } | Select-Object -Last 1
                if (-not $png) { throw "$(Split-Path $s -Leaf) に cshot がありません" }
            }
            $scale = Assert-WindowSize $png $win $name
            Copy-Item $png (Join-Path $Out "$name.png") -Force
            $size = Get-PngSize $png
            Write-Output ("{0}: {1}×{2}（窓 {3}×{4}、拡大率 {5}）← {6}" -f $name, $size.W, $size.H, $win.w, $win.h, $scale, $png)
            $done += $name
            $frontFails = 0
            break
        } catch {
            if (-not $frontError) { throw }
            $frontFails++
            if ($frontFails -ge 2) {
                $locked = [bool](Get-Process LogonUI -ErrorAction SilentlyContinue)
                throw "窓を前に出せない失敗が 2 回続きました（LogonUI: $(if ($locked) { '動いている。画面に鍵が掛かっています' } else { '無し' })）。入力は送らずに止めます。撮れた絵: $($done -join ', ')"
            }
            Write-Output "${name}: 窓を前に出せませんでした。起動し直して、もう 1 回だけ試します"
        } finally {
            [void](Invoke-Drive @('stop'))
        }
    }
}
