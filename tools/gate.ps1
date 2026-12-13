# 関門をまとめて回す（CLAUDE.md の「関門」）。落ちた段があれば、終了コード 1 で終わる。
#
#   powershell -NoProfile -File tools\gate.ps1 -Stage commit   … ① コミットの前: フォーマット、clippy（警告 0）、単体テストの全部（一時フォルダーに物を残さないかも見る）、突き合わせの道具、道具のテスト
#   powershell -NoProfile -File tools\gate.ps1 -Stage review   … ② レビューに出す前: ① と、release ビルド、SVG の描き方の突き合わせ（release）、E2E テスト、編集欄の突き合わせの短い表
#   powershell -NoProfile -File tools\gate.ps1 -Stage merge    … ④ 取り込んだ後: ② と、字の突き合わせの 2 組。続けて Electron 版との撮り比べ
#   -FormatOnly を付けると、フォーマットだけを見る（コミットの前のフックが使う）
#   -SkipE2E を付けると、E2E テストを飛ばす（飛ばしたことを出力に残すので、別に回して結果を報告する）。
#     E2E は窓を出さずに回し、画面の鍵も取らないので、ユーザーが同じ PC で作業していても回してよい（tools\e2e\README.md）
#
# 重い cargo は、並列の作業ツリーがあるときは同時に動く数を絞る道具（.claude\worktrees\cargo-serial.ps1）を通す。
# Electron 版との撮り比べ（tools\visual\run.ps1・stress.ps1）は数分かかり、画面を使うので、ここでは回さない。④ の後に別に回す。
param(
    [ValidateSet('commit', 'review', 'merge')][string]$Stage = 'commit',
    [switch]$FormatOnly,
    [switch]$SkipE2E
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location $repo

# 作業ツリーからでも、元のリポジトリの cargo-serial.ps1 を見つける
$common = (& git rev-parse --path-format=absolute --git-common-dir).Trim()
$serial = Join-Path (Split-Path $common) '.claude\worktrees\cargo-serial.ps1'
function Invoke-Cargo {
    if (Test-Path $serial) { & powershell -NoProfile -File $serial @args } else { & cargo @args }
}

# 一時フォルダーに物を残さないかを見ながら、コマンドを回す（tools\temp-leak-check.mjs）。コマンドは専用の空の %TEMP% で回り、
# 終わりに何か残っていれば、名前を出して落ちる。2026-12-06 に、単体テストが jade-core-save-* を 9,000 個以上残していた。
# 本物の %TEMP% の前後の数を比べないのは、並列の作業ツリーが同時に回すので、よその物を拾って誤って落とすため
function Invoke-NoLeak([string]$Name, [string[]]$Command) {
    # 道具は UTF-8 で出す。窓のコードページが 932 だと、残った物の名前や日本語の文が化けて読めない（SVG の段と同じ）
    $encoding = [Console]::OutputEncoding
    try {
        [Console]::OutputEncoding = [Text.Encoding]::UTF8
        & node (Join-Path $repo 'tools\temp-leak-check.mjs') run $Name -- @Command
    } finally {
        [Console]::OutputEncoding = $encoding
    }
}

$failed = New-Object System.Collections.Generic.List[string]
. (Join-Path $PSScriptRoot 'gate-step.ps1')
# 段の終わりに、段が残した jade-gpui.exe を探す所（この作業ツリーの target。ほかの作業ツリーの物には触らない。
# 同じ作業ツリーでも、段の外で起動された物（drive.ps1・手で回す E2E）は、段の木で見分けて触らない。tools\gate-step.ps1）と、
# 段ごとの子のスクリプトと出力を書く所（NN.ps1・NN.log。次の回が上書きする）
$GateAppRoot = Join-Path $repo 'target'
$GateStepDir = Join-Path $repo 'target\gate-steps'
# 段の上限（秒）。ふだんの時間（2026-12-12 の b54〜b56）の数倍にする。cargo の段は、cargo-serial.ps1 の空き待ちも含むので長い。
# 名前の無い段は 5 分（Invoke-Step の既定）。すべての段を、環境変数 JADE_GATE_TIMEOUT_SEC の秒数に差し替えられる
$limitCargo = 45 * 60      # clippy 2〜13 秒、release ビルド 2〜48 秒、SVG の突き合わせ 12〜43 秒（ほかの作業ツリーのビルドを待つ分を見込む）
$limitUnit = 40 * 60       # 単体テスト 132〜154 秒。ほかの関門と重なった 12/12 21:06 に 1,056 秒（20 分の 9 割）が出た
$limitE2E = 90 * 60        # E2E 全体 約 18 分（511〜781 秒）。重なった負荷の 12/12 19:16 に 2,426 秒（45 分の 9 割）が出た
$limitTools = 15 * 60      # 道具のテスト 32〜92 秒。1 件の上限（下の 7 分）に、ほかのテストの分を足しても収まるように
$limitParity = 15 * 60     # 編集欄の突き合わせの短い表 約 3〜4 分、字の突き合わせ 1 組 約 100 秒 × 2

Invoke-Step 'フォーマット' { & cargo fmt --all --check }
# 取り込みのぶつかりの印（<<<<<<< ・>>>>>>> ）が、追跡しているファイルに残っていないか（揺れない・1 秒より短い）
if (-not $FormatOnly) { Invoke-Step '取り込みの印' { & node (Join-Path $repo 'tools\conflict-markers.mjs') } }
# 索引の文のファイルに、CRLF・混ざった行末・制御文字が無いか（2026-12-02 の d737e310。揺れない・1 秒より短い）
if (-not $FormatOnly) { Invoke-Step '文のファイルの行末と制御文字' { & node (Join-Path $repo 'tools\text-check.mjs') } }
# 外に出せない物（例でないメールアドレス・内向きの IP アドレス・この PC の一覧の言葉）が、作業ツリーに無いか。
# 公開用のリポジトリに書き出す中身になるので、入る前に止める（2026-12-06。文書に個人のメールアドレスが残っていた。1 秒より短い）
if (-not $FormatOnly) { Invoke-Step '外に出せない物' { & node (Join-Path $repo 'tools\public-export.mjs') check } }
# 縮まない物（flex_none）に負の余白を付けると、taffy が容器の幅を小さく計る（R121。1 秒より短い）
if (-not $FormatOnly) { Invoke-Step '縮まない物の負の余白' { & node (Join-Path $repo 'tools\flex-margin-lint.mjs') } }
# 保存の列（save_queue::write）の外で、Vault のメモのファイルを書く・動かす・消す・作る呼び出しを止める（R162 の 3。1 秒より短い）
if (-not $FormatOnly) { Invoke-Step '保存の列の外の書き込み' { & node (Join-Path $repo 'tools\vault-write-lint.mjs') } }
# 編集欄の update の中から、同じ編集欄を read する書き方（2.6.0 の panic。1 秒より短い）
if (-not $FormatOnly) { Invoke-Step '編集欄の入れ子の read' { & node (Join-Path $repo 'tools\reentry-lint.mjs') } }
# 後のコマ（on_next_frame・after_layout・spawn）で、編集欄の選択か本文を変える書き方（待つ間に打った字が違う所に入る。種 20261330。1 秒より短い）
if (-not $FormatOnly) { Invoke-Step '後のコマで選択を変える所' { & node (Join-Path $repo 'tools\deferred-selection-lint.mjs') } }
# 画面の日本語の文が、訳した・訳さない・まだの 3 つのどれかに入っているか。英語の表の崩れも見る（docs/i18n.md。1 秒より短い）
if (-not $FormatOnly) { Invoke-Step '訳の見落とし（i18n）' { & node (Join-Path $repo 'tools\i18n-check.mjs') } }
if (-not $FormatOnly) {
    # 警告を 1 つでも出したら落とす。「-- -D warnings」は PowerShell の引数の受け渡しで「--」が消えるので、出力を数える。
    # 依存の crate についての「将来の Rust で通らなくなる」という知らせは、このリポジトリの警告ではないので数えない
    Invoke-Step 'clippy（警告 0）' {
        $lines = Invoke-Cargo clippy --workspace --all-targets 2>&1 | ForEach-Object { "$_" }
        $code = $LASTEXITCODE
        $warn = @($lines | Where-Object { $_ -match '^warning: ' -and $_ -notmatch 'will be rejected by a future version of Rust' })
        $lines
        if ($code -eq 0 -and $warn.Count -gt 0) { $global:LASTEXITCODE = 1 } else { $global:LASTEXITCODE = $code }
    } -TimeoutSec $limitCargo
    # 単体テストが、本物のエラーの記録（%APPDATA%\jade-gpui\logs\errors.log）に書いていないかを、最後の「レビューの手がかり」で出す
    # （合否には入れない）。会社の PC の記録に、cargo test の作り物の失敗が 6 回残り、ユーザーが不具合として読んだ（2026-12-02）。
    # 守りの芯は errlog.rs の dir()（テストでは None）と単体テスト。関門は多くの会話が並んで回すので、直していない枝の
    # cargo test が書いた行を拾って誤って落とさないよう、ここでは前の大きさを覚えるだけにする。本物のファイルは読むだけ
    $errlogMark = Join-Path $repo 'target\errlog-mark.txt'
    & node (Join-Path $repo 'tools\errlog-guard.mjs') snapshot $errlogMark
    # 単体テストは、一時フォルダーに物を残さないかも見る（残した物があれば、名前を出して落ちる）
    Invoke-Step '単体テスト（一時フォルダーに残さない）' {
        $cmd = if (Test-Path $serial) { @('powershell', '-NoProfile', '-File', $serial, 'test', '--workspace') } else { @('cargo', 'test', '--workspace') }
        Invoke-NoLeak 'cargo-test' $cmd
    } -TimeoutSec $limitUnit
    if ($Stage -ne 'commit') {
        Invoke-Step 'release ビルド' { Invoke-Cargo build --release -p jade-gpui } -TimeoutSec $limitCargo
        # SVG を描く先に掛からない物を飛ばす描き方（R147。editor\svg_tiles.rs の render_culled）を、前の描き方と画素で比べる
        # テストを、release で回す。関門 ① の debug では描くのが遅いので、図ごとに 30 通りしか回さない。release では 200 通り
        # （約 2 分）。2026-12-02 に、release の 200 通りがどの関門にも入っていないと、レビューで指摘された
        # 落ちた段は最後の 30 行しか見せないので、出力を残らずファイルに書き、やり直しに要る種の行（「種 N で約束が破れました
        # （JADE_RANDOM_SEED=N …）」。jade-core の seeded.rs）とファイルの場所を最後に出す。7 つとも落ちると出力は 1300 行ほどで、
        # 種の行が最後の 30 行に入らなかった（2026-12-02 のレビュー）
        # cargo の出力は UTF-8。窓のコードページが 932 だと、PowerShell が cp932 として読んで種の行が化け、拾えなかった
        # （2026-12-02 の追いレビュー）。この段の間だけ UTF-8 で読み、終わったら戻す。拾う形も、化けない ASCII の
        # 「RANDOM_SEED=数」に寄せる
        Invoke-Step 'SVG の描き方の突き合わせ（release）' {
            $log = Join-Path $repo 'target\gate-same-as-whole.log'
            $encoding = [Console]::OutputEncoding
            try {
                [Console]::OutputEncoding = [Text.Encoding]::UTF8
                $lines = Invoke-Cargo test --release -p jade-gpui same_as_whole 2>&1 | ForEach-Object { "$_" }
                $code = $LASTEXITCODE
            } finally {
                [Console]::OutputEncoding = $encoding
            }
            $lines | Set-Content -Encoding utf8 $log
            $lines
            if ($code -ne 0) {
                $lines | Where-Object { $_ -match 'RANDOM_SEED=\d+' }
                # 英数字だけのやり直しのコマンドも出す（出力を受ける側が、コードページの違う読み方をしても化けない）
                $lines | ForEach-Object { [regex]::Matches($_, 'RANDOM_SEED=(\d+)') } | ForEach-Object { $_.Groups[1].Value } | Select-Object -Unique |
                    ForEach-Object { "rerun: JADE_RANDOM_SEED=$_ JADE_RANDOM_RUNS=1 cargo test --release -p jade-gpui same_as_whole" }
                "全部の出力: $log"
            }
            $global:LASTEXITCODE = $code
        } -TimeoutSec $limitCargo
        $e2e = Join-Path $repo 'tools\e2e\run.ps1'
        if ($SkipE2E) {
            Write-Output '--  E2E テスト（-SkipE2E で飛ばした。別に tools\e2e\run.ps1 を回す）'
        } elseif (Test-Path $e2e) {
            Invoke-Step 'E2E テスト' { & powershell -NoProfile -File $e2e } -TimeoutSec $limitE2E
        } else {
            Write-Output '--  E2E テスト（tools\e2e\run.ps1 がまだ無い。verify スキルで画面を確かめる）'
        }
        # 編集欄の突き合わせの短い表（docs\cm-parity.md。4 つの本文 × 置く所 × 操作 1 つ、約 3〜4 分）。Electron 版の編集欄と
        # 同じ操作を流し、組ごとの食い違いの件数が既知の件数（tools\cm-parity\known-quick.json）を超えたら落とす。
        # Electron 版（npm install・renderer\vendor のビルド済み）が無ければ、回さずに飛ばしたと出す
        $cmRepo = if ($env:JADE_ELECTRON_REPO) { $env:JADE_ELECTRON_REPO } else { 'C:\projects\Jade' }
        if ($SkipE2E) {
            Write-Output '--  編集欄の突き合わせ（-SkipE2E で飛ばした。別に node tools\cm-parity\run.mjs table --quick --check tools\cm-parity\known-quick.json を回す）'
        } elseif ((Test-Path (Join-Path $cmRepo 'node_modules\electron\dist\electron.exe')) -and (Test-Path (Join-Path $cmRepo 'renderer\vendor\codemirror.js'))) {
            Invoke-Step '編集欄の突き合わせ（短い表）' { & node (Join-Path $repo 'tools\cm-parity\run.mjs') table --quick --check (Join-Path $repo 'tools\cm-parity\known-quick.json') } -TimeoutSec $limitParity
        } else {
            Write-Output "--  編集欄の突き合わせ（Electron 版が $cmRepo に無いか、ビルドが済んでいないので飛ばした。JADE_ELECTRON_REPO で場所を指せる）"
        }
    }
    # 突き合わせの道具と道具のテストは、どの段でも回す（合わせて数秒）。2026-11-29 に、文を Electron 版に合わせる直しが
    # 関門 ① を通ったまま、対応表（parity-commands.tsv）と食い違い、取り込んだ後の ④ で初めて落ちた
    # parity-e2e-check は、Electron 版の E2E の表（docs\parity-e2e.tsv）と、jade-rs の E2E のケース（tools\e2e\cases）の食い違いを見る
    # parity-test-check は、Electron 版の renderer・unit のテストの 1 件ずつと jade-rs のテストの棚卸し（docs\parity-tests.tsv）を見る
    foreach ($tool in 'parity-command-check', 'parity-css-check', 'parity-cursor-check', 'parity-string-check', 'parity-event-check', 'parity-e2e-check', 'parity-test-check') {
        $file = Join-Path $repo "tools\$tool.mjs"
        if (Test-Path $file) { Invoke-Step "突き合わせ: $tool" { & node $file } }
    }
    # 色・形・アイコンの表（themes_gen.rs など）と、jade-rs でわざと違えた値の一覧（docs\theme-overrides.tsv）が、
    # 出典（Electron 版の themes.css と apps\jade-gpui\themes\overrides.css）から作った物と同じか。
    # 2026-12-01 まで関門に入っておらず、上書きの一覧が overrides.css とずれても止まらなかった
    $jadeDir = if ($env:JADE_DIR) { $env:JADE_DIR } else { 'C:\projects\Jade' }
    if (Test-Path (Join-Path $jadeDir 'renderer\themes.css')) {
        Invoke-Step '生成した表: gen-themes --check' { & node (Join-Path $repo 'tools\gen-themes.mjs') --check $jadeDir }
    } else {
        # 何も比べずに黙って進まない（字の突き合わせ・-SkipE2E と同じく、飛ばしたことを残す）
        Write-Output "--  生成した表: gen-themes --check（Electron 版の themes.css が $jadeDir に無いので飛ばした。JADE_DIR で場所を指せる）"
    }
    $tests = @(Get-ChildItem (Join-Path $repo 'tools') -Filter '*.test.mjs' | ForEach-Object { $_.FullName })
    # 1 件が 7 分を超えたら、node がそのテストの名前を出して落とす（段の上限で止まると、どのテストで固まったかがわからない）。
    # 7 分は、E2E の lib が自分で時間切れを出すまでの長さ（起動の鍵を待つ 300 秒 + 命令を受け付けるまでの 60 秒。tools\e2e\lib.mjs の
    # START_LOCK_WAIT・START_GPU_TIMEOUT。鍵はほかの会話の E2E と分け合う）に、止めて一時フォルダーを消す分を足した物。
    # これより短いと、lib の詳しい知らせ（止まった起動の段・鍵の持ち主）より先に、名前だけの時間切れで落ちる。
    # --test-force-exit が無いと、時間切れのテストが残したタイマーや子のプロセスでファイルのプロセスが終わらず、
    # node --test は名前を出したあとも段の上限まで待ち続ける（2026-12-13 に node 24 で確かめた）
    if ($tests.Count) { Invoke-Step '道具のテスト（一時フォルダーに残さない）' { Invoke-NoLeak 'node-tests' (@('node', '--test', '--test-timeout=420000', '--test-force-exit') + $tests) } -TimeoutSec $limitTools }
    # PowerShell の道具のテスト（tools\test-*.ps1。画面は操作しない）
    foreach ($ps in @(Get-ChildItem (Join-Path $repo 'tools') -Filter 'test-*.ps1')) {
        # 段は子のプロセスで回るので、段の中では文字列の変数だけを使う（tools\gate-step.ps1）
        $path = $ps.FullName
        $psName = $ps.BaseName
        Invoke-Step "道具のテスト: $psName" { Invoke-NoLeak $psName @('powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $path) } -TimeoutSec $limitTools
    }
    if ($Stage -eq 'merge') {
        # 字の突き合わせ（Electron 版と、画面の字の色・太さ・大きさ・字体と、アイコン・地・枠の線の色を比べる。tools\parity-text）。
        # 1 組に 100 秒ほどかかるので、ここでは 2 組（窓枠の Light とブロックの Dark）だけ。全部の 7 組は node tools\parity-text\run.mjs で回す。
        # ウィンドウを出さないので、ユーザーが作業していても回せる。Electron 版（C:\projects\Jade）が無ければ、回さずに通る
        $jadeRepo = if ($env:JADE_ELECTRON_REPO) { $env:JADE_ELECTRON_REPO } else { 'C:\projects\Jade' }
        if (Test-Path (Join-Path $jadeRepo 'test\e2e\lib.js')) {
            Invoke-Step '字の突き合わせ（2 組）' { & node (Join-Path $repo 'tools\parity-text\run.mjs') --pairs 'light:frame,dark:block' } -TimeoutSec $limitParity
        } else {
            # 何も比べずに OK と出さない（-SkipE2E と同じく、飛ばしたことを残す）
            Write-Output "--  字の突き合わせ（Electron 版が $jadeRepo に無いので飛ばした。JADE_ELECTRON_REPO で場所を指せる）"
        }
        Write-Output '--  続けて、Electron 版との撮り比べを回す（tools\visual\run.ps1 と stress.ps1）'
    }
    if ($Stage -ne 'commit') {
        # レビューの手がかり（テストに足した待ち・飛ばし、テストの変更が無いコミット）。合否には入れない
        # （並列の直しを運で止めないため。レビュー役が 1 行ずつ見る。REVIEW.md の 10）
        Write-Output '--  レビューの手がかり（合否に入れない。レビュー役が 1 行ずつ見る）'
        $ErrorActionPreference = 'Continue'
        & node (Join-Path $repo 'tools\review-hints.mjs') 2>&1 | ForEach-Object { Write-Output "    $_" }
        & node (Join-Path $repo 'tools\errlog-guard.mjs') check $errlogMark 2>&1 | ForEach-Object { Write-Output "    $_" }
        $ErrorActionPreference = 'Stop'
    }
}

if ($failed.Count) {
    Write-Output ('落ちた段: ' + ($failed -join '、'))
    exit 1
}
Write-Output '全部通りました'
exit 0
