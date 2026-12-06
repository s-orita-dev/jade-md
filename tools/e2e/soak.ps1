# 無作為の操作のテストを長く回す（tools\e2e\README.md の「無作為の操作のテスト」。docs\parity-random.md）。
# 編集欄を -Runs 通り、続けてアプリ全体を -Minutes 分。ウィンドウを出さず、画面の鍵も取らないので、ユーザーが作業していても回せる。
# 同じ PC でほかのセッションも E2E を回すので、同時に 1 つだけにする（このスクリプトの中では順に回す）。
#
#   powershell -NoProfile -File tools\e2e\soak.ps1                       編集欄 500 通り・アプリ全体 20 分（種は時刻から）
#   powershell -NoProfile -File tools\e2e\soak.ps1 -Seed 123 -Minutes 30  種を決めてやり直す
#   powershell -NoProfile -File tools\e2e\soak.ps1 -OnlySlowDisk          遅いディスクの段だけ
#
# 最後に、遅いディスクの段を回す: ui-state.json を読むケースのファイルを、ディスクの読み書きを -SlowDiskMs ミリ秒遅く見せかけて
#   （JADE_E2E_SLOW_DISK_MS）回す。設定のファイルは裏のスレッドで書く（R162）ので、画面が変わった直後に読むケースは、書く前の
#   中身を読んで、ときどき落ちた（2026-12-02。settings の「数値の欄は…」と「形の欄は…」）。遅くすると、その競り合いが起きやすい
#   （直す前の版で、100ms では 2 回とも、どちらかが落ちた。300ms では、待つ時間の長いケース（flows）が、遅さだけで時間切れになった）。
#   ファイルは、ケースの中に appFile('ui-state.json') がある物を、回すたびに探す（足したケースも入る）
#
# 先に release 版を作っておく（cargo build --release -p jade-gpui）。どれかで約束が破れた・落ちたら終了コード 1。
param(
    [int]$Runs = 500,
    [int]$Minutes = 20,
    [long]$Seed = -1,
    [int]$SlowDiskMs = 100,
    [switch]$OnlySlowDisk
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$run = Join-Path $repo 'tools\e2e\random\run.mjs'
$failed = 0
if (-not $OnlySlowDisk) {
    if ($Seed -lt 0) { $Seed = [long]((Get-Date).ToFileTimeUtc() % 1000000000) }
    Write-Output "種 $Seed（同じ並びは -Seed $Seed でやり直せる）"
    # 編集欄は種から -Runs 通り（種, 種+1, …）を回すので、種どうしの範囲が重ならないよう、種の 10 万倍から始める
    & node $run editor --runs $Runs --seed ($Seed * 100000)
    if ($LASTEXITCODE -ne 0) { $failed++ }
    & node $run app --minutes $Minutes --seed $Seed
    if ($LASTEXITCODE -ne 0) { $failed++ }
}
# 遅いディスクの段。motion は外す（動きの途中を読むケースが、遅いディスクでは読むのが遅れて落ちる。ファイルの読み方とは関わらない）
$slowSkip = @('motion')
$slowFiles = Get-ChildItem (Join-Path $repo 'tools\e2e\cases') -Filter '*.test.mjs' |
    Where-Object { Select-String -Path $_.FullName -SimpleMatch "appFile('ui-state.json')" -Quiet } |
    ForEach-Object { $_.Name -replace '\.test\.mjs$', '' } |
    Where-Object { $slowSkip -notcontains $_ } |
    Sort-Object
if (-not $slowFiles) { throw 'ui-state.json を読むケースのファイルが見つかりません（探し方が壊れた）' }
Write-Output "遅いディスク（$SlowDiskMs ms）で回すファイル: $($slowFiles -join ', ')（外したもの: $($slowSkip -join ', ')）"
$env:JADE_E2E_SLOW_DISK_MS = "$SlowDiskMs"
try {
    & powershell -NoProfile -File (Join-Path $repo 'tools\e2e\run.ps1') -File ($slowFiles -join ',')
    if ($LASTEXITCODE -ne 0) { $failed++ }
} finally {
    Remove-Item Env:JADE_E2E_SLOW_DISK_MS -ErrorAction SilentlyContinue
}
if ($failed) {
    Write-Output "約束が破れた回しが $failed 個あります（上の出力の種と並び）"
    exit 1
}
Write-Output '約束は破れませんでした'
exit 0
