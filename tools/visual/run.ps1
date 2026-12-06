# Electron 版 Jade と jade-gpui を、同じ見本の Vault・同じ窓の大きさ・同じテーマと形で起動し、scenes.json の場面を撮って並べる。
#
#   powershell -NoProfile -File tools\visual\run.ps1                      … 5 組（Light・Dark × 窓枠・ブロックと、帳面）を撮る
#   帳面（ledger）は形をテーマが決める（Electron 版の themelist.js の shapeKeyOf）ので、形の設定は窓枠のまま 1 組だけ撮る
#   powershell -NoProfile -File tools\visual\run.ps1 -Configs light:frame … 1 組だけ撮る
#
# 出力: <リポジトリ>\.audit\visual\<時刻>\<テーマ>-<形>\
#   electron\<場面>.png  Electron 版（capturePage。隠したウィンドウを撮る）
#   gpui\<場面>.png      jade-gpui（drive.ps1 の cshot。ウィンドウの中身）
#   side\<場面>.png      左に Electron 版、右に jade-gpui
#   diff\<場面>.png      違う画素を赤で塗った画像（文字の描き方が違うので一致は求めない。違う所を探す手がかり）
#   summary.tsv          場面ごとの違う画素の割合
#
# 前提: release 版の jade-gpui（cargo build --release -p jade-gpui）、Electron 版の作業ツリー（-Jade。renderer\vendor が要る）、node。
# 画面の鍵（%TEMP%\jade-verify-screen.lock）は drive.ps1 の launch で取り、Electron 版を撮る間も持ったまま、stop で返す。
param(
    [string]$Jade = 'C:\projects\Jade',
    [string[]]$Configs = @('light:frame', 'dark:frame', 'light:block', 'dark:block', 'ledger:frame'),
    # 窓の大きさ（論理ピクセル）。jade-gpui の既定と同じ
    [int]$Width = 1280,
    [int]$Height = 800,
    [string]$Out = '',
    # 撮る手順のファイル（このフォルダの中。既定は scenes.json。右クリックのメニューは menus-scenes.json）
    [string]$Scenes = 'scenes.json',
    # 見本の Vault（既定はこのフォルダの vault。画像の比べなど、場面に合わせた Vault を渡すとき）
    [string]$SampleVault = ''
)
$ErrorActionPreference = 'Stop'

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
# 一時ファイルは作業ツリーごとに分ける（drive.ps1 と同じ名前の付け方）。分けないと、ほかの作業ツリーが画面の鍵を待つ間に上書きし、違う設定で撮られる
$repoKey = -join ([Security.Cryptography.MD5]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($repo.ToLowerInvariant())) |
    Select-Object -First 4 | ForEach-Object { $_.ToString('x2') })
$drive = Join-Path $repo '.claude\skills\verify\scripts\drive.ps1'
if (-not $Out) { $Out = Join-Path $repo (".audit\visual\" + (Get-Date -Format 'yyyyMMdd-HHmmss')) }
if (-not (Test-Path (Join-Path $Jade 'renderer\vendor\codemirror.js'))) { throw "Electron 版の renderer\vendor がありません: $Jade（npm run build:vendor）" }
if (-not (Test-Path (Join-Path $repo 'target\release\jade-gpui.exe'))) { throw 'release 版の jade-gpui がありません（cargo build --release -p jade-gpui）' }

# 一時フォルダに作る物（見本の写し・手順のファイル・ui-state）は、終わりに消す。作業ツリーごとの名前なので、消さないと
# 作業ツリーが増えるたびに %TEMP% に積もる（2026-12-06。tools\temp-leak-check.mjs）。撮った画像は $Out（.audit の下）に出すので消さない
function Remove-VisualTemp {
    Remove-Item (Join-Path $env:TEMP "jade-visual-vault-$repoKey") -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item (Join-Path $env:TEMP "jade-visual-steps-$repoKey.txt") -Force -ErrorAction SilentlyContinue
    Remove-Item (Join-Path $env:TEMP "jade-visual-ui-state-$repoKey.json") -Force -ErrorAction SilentlyContinue
}
# 途中で落ちたとき（throw）も消してから、そのまま落とす
trap { Remove-VisualTemp; break }

# 見本の Vault を一時フォルダに写し、更新日時を決まった日にする（ホーム画面・一覧の日付が撮るたびに変わらないように）。
# 同じ時刻だと「最近更新したメモ」の並びが撮るたびに入れ替わるので、パスの順に 1 分ずつずらす。
# Electron 版には、electron-shoot.js がこの写しの更新日時をそのまま写す
$vault = Join-Path $env:TEMP "jade-visual-vault-$repoKey\vault"
Remove-Item (Split-Path $vault) -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Split-Path $vault) | Out-Null
Copy-Item $(if ($SampleVault) { $SampleVault } else { Join-Path $PSScriptRoot 'vault' }) $vault -Recurse
$fixed = Get-Date -Year 2025 -Month 1 -Day 15 -Hour 12 -Minute 0 -Second 0
$i = 0
Get-ChildItem $vault -Recurse -File | Sort-Object FullName | ForEach-Object { $_.LastWriteTime = $fixed.AddMinutes($i); $i++ }

$sceneDoc = Get-Content (Join-Path $PSScriptRoot $Scenes) -Raw -Encoding UTF8 | ConvertFrom-Json
$steps = $sceneDoc.steps
# 場面のファイルに roots（見本の Vault の中のフォルダ名）があれば、それぞれを別のルートとして開く（ルートが 2 つ以上の場面。
# 2 つ目以降のルートのメモの場所が分からず、題が空になり保存できなかった不具合の確かめ）。Electron 版は electron-shoot.js が
# 一時の roots.json に、jade-gpui は ui-state の roots に書く
$sceneRoots = @($sceneDoc.roots | Where-Object { $_ })

# scenes.json のキー（Ctrl+Shift+P）を SendKeys の書き方（^+p）にする
function ConvertTo-SendKeys($combo) {
    $parts = $combo -split '\+'
    $name = $parts[-1]
    # 修飾キーが無いとき、$parts[0..-1] は先頭と末尾を返すので、範囲を作らない
    $modNames = if ($parts.Count -gt 1) { $parts[0..($parts.Count - 2)] } else { @() }
    $mods = ($modNames | ForEach-Object {
            switch ($_) { 'Ctrl' { '^' } 'Shift' { '+' } 'Alt' { '%' } default { throw "知らない修飾キー: $combo" } }
        }) -join ''
    $key = switch ($name) {
        'Enter' { '{ENTER}' } 'Escape' { '{ESC}' } 'Tab' { '{TAB}' }
        'PageDown' { '{PGDN}' } 'PageUp' { '{PGUP}' } 'Home' { '{HOME}' } 'End' { '{END}' }
        'Backspace' { '{BACKSPACE}' } 'Delete' { '{DELETE}' }
        'ArrowUp' { '{UP}' } 'ArrowDown' { '{DOWN}' } 'ArrowLeft' { '{LEFT}' } 'ArrowRight' { '{RIGHT}' }
        { $_ -match '^F\d{1,2}$' } { "{$name}" }
        default { if ($name.Length -eq 1) { $name.ToLowerInvariant() } else { throw "知らないキー: $combo" } }
    }
    "$mods$key"
}

# drive.ps1 run に渡す手順のファイル（1 行 1 手）
$runFile = Join-Path $env:TEMP "jade-visual-steps-$repoKey.txt"
$lines = foreach ($s in $steps) {
    if ($s.app -and $s.app -ne 'gpui') { continue }
    if ($s.click) { "cclick $($s.click[0]) $($s.click[1])" }
    elseif ($s.rclick) { "crclick $($s.rclick[0]) $($s.rclick[1])" }
    # ホイール（jade-gpui だけ。drive の wheel: ウィンドウの左上からの位置と目盛り。負は手前へ = 下へ送る）
    elseif ($s.wheel) { "wheel $($s.wheel[0]) $($s.wheel[1]) $($s.wheel[2])" }
    elseif ($s.key) { "keys $(ConvertTo-SendKeys $s.key)" }
    elseif ($s.text) { "text $($s.text)" }
    elseif ($s.wait) { "wait $($s.wait)" }
    elseif ($s.shot) { "cshot $($s.shot)" }
}
[IO.File]::WriteAllLines($runFile, [string[]]$lines, (New-Object Text.UTF8Encoding $false))

foreach ($cfg in $Configs) {
    $theme, $shape = $cfg -split ':'
    $dir = Join-Path $Out "$theme-$shape"
    $eDir = Join-Path $dir 'electron'
    $gDir = Join-Path $dir 'gpui'
    New-Item -ItemType Directory -Force $eDir, $gDir | Out-Null
    Write-Output "== $theme・$shape"

    # jade-gpui の設定と窓の大きさ（ui-state.json。項目名は Electron 版の prefs と同じ）
    # ・情報パネルは閉じて始める（Electron 版の初回と同じ。jade-gpui の初回は開いている）
    # ・呼び出しのキーは使わない（ユーザーがふだん使う Jade が同じキーを持っていて、下の帯に登録の失敗が出るため）
    $ui = @{
        prefs     = @{ theme = $theme; shape = $shape; windowGlass = $false; hotkey = '' }
        showPanel = $false
        # 前の版の項目 dark は書かない（書くと jade-gpui が明暗を引き継ぎ、帳面など明るいテーマが dark に置き換わる）
        window = @{ x = 40; y = 40; w = $Width; h = $Height; maximized = $false }
    }
    if ($sceneRoots.Count) { $ui.roots = @($sceneRoots | ForEach-Object { @{ name = $_; dir = (Join-Path $vault $_) } }) }
    $uiFile = Join-Path $env:TEMP "jade-visual-ui-state-$repoKey.json"
    [IO.File]::WriteAllText($uiFile, ($ui | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))

    # 前の実行が途中で止まって残した launch を片付ける（drive の stop は、残っていなければ何もしない）
    & powershell -NoProfile -File $drive stop | Out-Null
    # ルートを決めた場面は、引数で Vault を渡さず、ui-state の roots で開く（見本の写しをそのまま使う）
    $launch = if ($sceneRoots.Count) {
        & powershell -NoProfile -File $drive launch -NoVault -UiState $uiFile
    } else {
        & powershell -NoProfile -File $drive launch -Vault $vault -UiState $uiFile
    }
    if ($LASTEXITCODE -ne 0) { throw "jade-gpui を起動できません: $launch" }
    $evidence = ($launch | Where-Object { $_ -match '^証拠: ' }) -replace '^証拠: ', ''
    try {
        # 画面の鍵を持ったまま、Electron 版を撮る
        & node (Join-Path $PSScriptRoot 'electron-shoot.js') --jade $Jade --vault $vault --theme $theme --shape $shape --scenes $Scenes `
            --width $Width --height $Height --out $eDir
        if ($LASTEXITCODE -ne 0) { throw "Electron 版を撮れません（$theme・$shape）" }
        & powershell -NoProfile -File $drive run $runFile
        if ($LASTEXITCODE -ne 0) { throw "jade-gpui を撮れません（$theme・$shape）" }
        foreach ($s in $steps | Where-Object { $_.shot }) { Copy-Item (Join-Path $evidence "$($s.shot).png") $gDir }
    } finally {
        & powershell -NoProfile -File $drive stop | Out-Null
    }
    & powershell -NoProfile -File (Join-Path $PSScriptRoot 'compose.ps1') -Left $eDir -Right $gDir -Out $dir
}
Remove-VisualTemp
Write-Output "撮りました: $Out"
