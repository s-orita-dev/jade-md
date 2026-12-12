# ホームページの「コマンドプロンプトと Jade」の節（src/components/CmdPair.tsx）の右の窓の絵を、Rust 版 Jade で撮る。
# 左のコマンドプロンプトで echo が 1 行足すたびに、Jade がファイルを読み直して（help.md「外部での変更」: 0.4 秒ごと）見た目で出す所を、
# 本当に Jade に読み直させて撮る。撮るのは 4 枚: cmd-0（初めの 1 行だけ）〜 cmd-3（全部の行）。
#   1. 一時の Vault に、作業メモ.md の 1 行目だけを置いて起動する（左のペイン・情報パネルを閉じた窓。ui.json）
#   2. メモを開き、本文の終わり（空の最後の行）にカーソルを置く（カーソルのある行は記号が出るので、書いた行の外に置く）
#   3. drive.ps1 が写した Vault のコピーの作業メモ.md に、2 行目から 1 行ずつ足し（echo >> と同じく UTF-8・CRLF）、読み直しを待って撮る
# 行は、このフォルダの 作業メモ.md（ページも、ビルドの時に同じファイルを読む。src/data/cmd.ts）から取る。
# 画面への入力は drive.ps1 だけで行う。launch が「起動しました: PID」を出して 0 で終わったときだけ run し、失敗したら stop せずに止める
# （../take.ps1 と同じ決まり）。
#
# 使い方（リポジトリのルートで）:
#   powershell -NoProfile -File site\shots-src\cmd\take.ps1 [-ExePath <jade-gpui.exe>] [-Out <フォルダ>]
#   -ExePath  起動する exe（既定は target\release\jade-gpui.exe。drive.ps1 の -ExePath）
#   -Out      写す先（既定は site\public\shots）
param(
    [string]$ExePath = '',
    [string]$Out = ''
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$drive = Join-Path $repo '.claude\skills\verify\scripts\drive.ps1'
if (-not $Out) { $Out = Join-Path $repo 'site\public\shots' }
$noBom = New-Object Text.UTF8Encoding $false
$lines = @([IO.File]::ReadAllLines((Join-Path $PSScriptRoot '作業メモ.md'), $noBom) | Where-Object { $_ -ne '' })
if ($lines.Count -lt 2) { throw '作業メモ.md の行が 2 行より少ない' }

function Invoke-Drive([string[]]$a) {
    $prev = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $o = & powershell -NoProfile -File $drive @a 2>&1 | ForEach-Object { "$_" }
        [pscustomobject]@{ Code = $LASTEXITCODE; Out = @($o) }
    } finally {
        $ErrorActionPreference = $prev
    }
}
# 手順を一時のファイルに書いて run し、最後に撮った画像の場所を返す
function Invoke-Steps([string]$name, [string]$steps) {
    $f = Join-Path $work "steps-$name.txt"
    [IO.File]::WriteAllText($f, $steps, $noBom)
    $r = Invoke-Drive @('run', $f)
    if ($r.Code -ne 0) { throw "run に失敗しました（$name）: $($r.Out -join ' / ')" }
    $png = $r.Out | Where-Object { $_ -match '\.png$' } | Select-Object -Last 1
    if (-not $png) { throw "$name の画像がありません" }
    $png
}

$work = Join-Path $env:TEMP ('jade-site-cmd-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
$vault = Join-Path $work 'Vault'
New-Item -ItemType Directory -Force $vault, $Out | Out-Null
# 初めのファイルは、1 行目だけ（echo で書いた時と同じく、行の終わりは CRLF）
[IO.File]::WriteAllText((Join-Path $vault '作業メモ.md'), $lines[0] + "`r`n", $noBom)
try {
    $a = @('launch', '-Vault', $vault, '-UiState', (Join-Path $PSScriptRoot 'ui.json'))
    if ($ExePath) { $a += @('-ExePath', $ExePath) }
    $launch = Invoke-Drive $a
    if ($launch.Code -ne 0 -or -not ($launch.Out -match '^起動しました: PID')) {
        throw "launch に失敗しました。stop はしていません（前の launch が自分の物とは限らないため）: $($launch.Out -join ' / ')"
    }
    $launched = $true
    $copy = ($launch.Out | Where-Object { $_ -match '^Vault のコピー: ' } | Select-Object -First 1) -replace '^Vault のコピー: ', ''
    $file = Join-Path $copy '作業メモ.md'
    if (-not (Test-Path $file)) { throw "Vault のコピーに作業メモ.md がありません: $file" }
    # 開いて、本文の下の空いた所を押し、Ctrl+End で空の最後の行へ。マウスは題名の帯へ逃がす（ホバーを絵に残さない）
    $shots = @()
    $shots += Invoke-Steps 'cmd-0' "wait 1500`nkeys ^p`ntext 作業メモ`nwait 700`nkeys {ENTER}`nwait 2500`ncclick 400 450`nwait 400`nkeys ^{END}`nwait 700`nmove 300 22`nwait 400`ncshot cmd-0`n"
    for ($i = 1; $i -lt $lines.Count; $i++) {
        # echo の >> と同じく、ファイルの終わりに 1 行足す。Jade が読み直すのを待ち、カーソルを空の最後の行へ戻して撮る
        [IO.File]::AppendAllText($file, $lines[$i] + "`r`n", $noBom)
        $shots += Invoke-Steps "cmd-$i" "wait 1500`nkeys ^{END}`nwait 700`nmove 300 22`nwait 400`ncshot cmd-$i`n"
    }
    for ($i = 0; $i -lt $shots.Count; $i++) {
        Copy-Item $shots[$i] (Join-Path $Out "cmd-$i.png") -Force
        Write-Output "cmd-$i.png ← $($shots[$i])"
    }
} finally {
    if ($launched) { [void](Invoke-Drive @('stop')) }
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
