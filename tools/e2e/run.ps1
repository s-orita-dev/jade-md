# jade-gpui の E2E テスト。中身は tools\e2e\run.mjs（node:test で tools\e2e\cases\*.test.mjs を並べて回す）。
# 窓を出さずに release 版を起動し、キー・文字・マウスはアプリの中から流す（ユーザーの画面・キーボード・マウスを使わない）。
#
#   powershell -NoProfile -File tools\e2e\run.ps1                       … すべてのケース
#   powershell -NoProfile -File tools\e2e\run.ps1 -Case 新規,検索        … 名前に含む語で選ぶ
#   powershell -NoProfile -File tools\e2e\run.ps1 -File editing,sidebar … ケースのファイルで選ぶ（cases\<名前>.test.mjs）
#   powershell -NoProfile -File tools\e2e\run.ps1 -Break                … 期待をわざと外して、すべてのケースが落ちることを確かめる
#   powershell -NoProfile -File tools\e2e\run.ps1 -Failed               … 前の回に落ちたケースのあるファイルだけを、まるごと回し直す
#   -Jobs 8 で同時に回すファイルの数、-Repeat 10 で続けて回す回数を決める
# 1 ケースごとに OK・NG・既知（落ちると分かっている印のケースが、分かっている所で落ちた）を 1 行出す。NG があれば終了コード 1。
# 回し方・ケースの足し方は tools\e2e\README.md。
param(
    [string[]]$Case = @(),
    [string[]]$File = @(),
    [switch]$Break,
    [switch]$Failed,
    [int]$Jobs = 0,
    [int]$Repeat = 1
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not (Test-Path (Join-Path $repo 'target\release\jade-gpui.exe'))) { throw 'release 版がありません（cargo build --release -p jade-gpui）' }
$argv = @((Join-Path $PSScriptRoot 'run.mjs'))
# powershell -File に「a,b」と渡すと 1 つの文字列になるので、ここで分ける
foreach ($c in @($Case | ForEach-Object { $_ -split ',' } | Where-Object { $_ })) { $argv += @('--case', $c) }
foreach ($f in @($File | ForEach-Object { $_ -split ',' } | Where-Object { $_ })) { $argv += @('--file', $f) }
if ($Break) { $argv += '--break' }
if ($Failed) { $argv += '--failed' }
if ($Jobs -gt 0) { $argv += @('--jobs', "$Jobs") }
if ($Repeat -gt 1) { $argv += @('--repeat', "$Repeat") }
# node は進み具合を標準エラーにも出す。Stop のままだと、それを例外にして止めてしまう
$ErrorActionPreference = 'Continue'
& node @argv
exit $LASTEXITCODE
