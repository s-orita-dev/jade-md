# tools/dist の道具が共通で使う関数（dot-source して使う）。
#   置き場所（共有フォルダ）の探し方・版の比べ方・版の情報（Jade-latest.json）の読み書き・Cargo.toml の版・
#   インストーラーの作り方（Electron 版 Jade と同じ electron-builder の NSIS）

$ErrorActionPreference = 'Stop'

$DistRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$CargoToml = Join-Path $DistRoot 'apps\jade-gpui\Cargo.toml'
# 版の情報のファイル名。Electron 版（main/updates.js・build/release.js）と、apps/jade-gpui/src/update_check.rs の LATEST と同じ。
# Electron 版 1.x と GPUI 版（2.0.0 から）が同じファイルを読むので、版の番号は通しで上げていく
$LatestName = 'Jade-latest.json'
$Utf8NoBom = New-Object Text.UTF8Encoding $false

# 製品名。試験用（-Test）の物は、製品名・appId・インストール先・登録のキー・ショートカットがすべて別になる
$RealProduct = 'Jade'
$TestProduct = 'JadeTest'

# exe の隣に入れる、ライセンスのファイルの名前（dist.ps1 が入れる。インストーラーと zip の両方に入り、インストール先に置かれる）
#   LICENSE.txt は Jade 自身のライセンス、THIRD-PARTY-LICENSES.txt は exe に入っている第三者のソフトウェアの一覧
$LicenseName = 'LICENSE.txt'
$NoticeName = 'THIRD-PARTY-LICENSES.txt'

function Get-InstallerName([string]$Version, [string]$Product = $RealProduct) { "$Product-Setup-$Version.exe" }
function Get-ZipName([string]$Version, [string]$Product = $RealProduct) { "$Product-$Version-win.zip" }

# main を開いたフォルダ（作業ツリーで実行しても、同じ場所を返す）
function Get-MainCheckout {
    $common = git -C $DistRoot rev-parse --path-format=absolute --git-common-dir 2>$null
    if ($LASTEXITCODE -eq 0 -and $common) { return (Split-Path $common -Parent) }
    $DistRoot
}

# 置き場所を、-Dir、環境変数 JADE_RELEASE_DIR（Electron 版と同じ名前）、tools/dist/release.local.json の順に探す。
# release.local.json は Git に入れない。作業ツリーに無ければ、main を開いたフォルダのものを使う（Electron 版の localconfig.js と同じ）
function Resolve-ShareDir([string]$Dir) {
    if ($Dir) { return $Dir }
    if ($env:JADE_RELEASE_DIR) { return $env:JADE_RELEASE_DIR }
    foreach ($r in @($DistRoot, (Get-MainCheckout)) | Select-Object -Unique) {
        $f = Join-Path $r 'tools\dist\release.local.json'
        if (Test-Path $f) {
            $d = (Get-Content $f -Raw -Encoding UTF8 | ConvertFrom-Json).dir
            if ($d) { return $d }
        }
    }
    throw '置き場所が決まっていません。-Dir、環境変数 JADE_RELEASE_DIR、tools/dist/release.local.json（{ "dir": "\\\\server\\share" }）のどれかで指定してください'
}

# Electron 版 Jade のリポジトリ。check.ps1・jadetest.ps1 が、Electron 版の役（本物の electron の dist）を作るのに使う。
# 環境変数 JADE_ELECTRON_REPO、無ければ main を開いたフォルダの隣の Jade。
# インストーラーを作るのには要らない（設定は tools/dist/installer.json、electron-builder は tools/dist/node_modules にある）
function Resolve-JadeRepo {
    $repo = if ($env:JADE_ELECTRON_REPO) { $env:JADE_ELECTRON_REPO } else { Join-Path (Split-Path (Get-MainCheckout) -Parent) 'Jade' }
    $cli = Join-Path $repo 'node_modules\electron-builder\cli.js'
    if (-not (Test-Path $cli)) { throw "Electron 版 Jade のリポジトリ（node_modules の electron-builder）が見つかりません: $cli。環境変数 JADE_ELECTRON_REPO で場所を指定し、そこで npm install を済ませてください" }
    $repo
}

# インストーラーを作る electron-builder の cli.js（tools/dist の node_modules）。
# 無ければ、ここで npm ci する（package-lock.json で版を固定してある）。朝の release.ps1 を、入れ忘れで止めないため。
# それでも無ければ止める
function Resolve-ElectronBuilder {
    $cli = Join-Path $PSScriptRoot 'node_modules\electron-builder\cli.js'
    if (-not (Test-Path $cli)) {
        Write-Host "electron-builder がまだ入っていないので、tools\dist で npm ci します"
        Push-Location $PSScriptRoot
        try { Invoke-Checked 'tools\dist の npm ci' { npm ci --no-audit --no-fund 2>&1 | Out-Host } } finally { Pop-Location }
    }
    if (-not (Test-Path $cli)) { throw "electron-builder が見つかりません: $cli。tools\dist で npm ci を実行してください" }
    $cli
}

function Test-VersionText([string]$v) { $v -match '^\d+\.\d+\.\d+$' }

# a が b より新しければ true（major.minor.patch を数で比べる。update_check.rs の newer と同じ）
function Test-Newer([string]$a, [string]$b) {
    $pa = $a.Split('.') | ForEach-Object { [int]$_ }
    $pb = $b.Split('.') | ForEach-Object { [int]$_ }
    for ($i = 0; $i -lt 3; $i++) {
        if ($pa[$i] -ne $pb[$i]) { return $pa[$i] -gt $pb[$i] }
    }
    $false
}

# 置き場所の版の情報を読む。無ければ $null。壊れていれば止める
function Read-Latest([string]$Dir) {
    $path = Join-Path $Dir $LatestName
    if (-not (Test-Path $path)) { return $null }
    try {
        $info = [IO.File]::ReadAllText($path).TrimStart([char]0xFEFF) | ConvertFrom-Json
    } catch {
        throw "$path が読めません（壊れています）: $($_.Exception.Message)。直してから、もう一度実行してください"
    }
    if (-not (Test-VersionText $info.version)) { throw "$path の version が正しくありません: $($info.version)" }
    if ($info.withdrawn -and -not (Test-VersionText $info.withdrawn)) { throw "$path の withdrawn が正しくありません: $($info.withdrawn)" }
    $info
}

# 版の情報を書く（Electron 版の build/release.js・withdraw.js と同じ形: version・file（インストーラー）・date・withdrawn）。
# 途中で止まっても壊れたものを読ませないよう、.part に書いてから名前を変える
function Write-Latest([string]$Dir, [string]$Version, [string]$Withdrawn, [string]$Product = $RealProduct) {
    $info = [ordered]@{
        version = $Version
        file    = (Get-InstallerName $Version $Product)
        date    = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
    }
    if ($Withdrawn) { $info.withdrawn = $Withdrawn }
    $path = Join-Path $Dir $LatestName
    [IO.File]::WriteAllText("$path.part", ($info | ConvertTo-Json) + "`n", $Utf8NoBom)
    Move-Item "$path.part" $path -Force
}

# apps/jade-gpui/Cargo.toml の版（[package] の最初の version の行）
function Get-CargoVersion {
    $m = [regex]::Match([IO.File]::ReadAllText($CargoToml), '(?m)^version = "([^"]*)"')
    if (-not $m.Success) { throw "$CargoToml に version の行がありません" }
    $m.Groups[1].Value
}

function Set-CargoVersion([string]$Version, [string]$Toml = $CargoToml) {
    $text = [IO.File]::ReadAllText($Toml)
    $text = ([regex]'(?m)^version = "[^"]*"').Replace($text, "version = `"$Version`"", 1)
    [IO.File]::WriteAllText($Toml, $text, $Utf8NoBom)
}

# 重い cargo を呼ぶ。環境変数 JADE_CARGO_WRAPPER に PowerShell の道具（cargo と同じ引数を取るもの）があれば、それを通す
#   （同じ機械で cargo を同時にいくつも動かさないための道具を挟めるように。無ければ cargo をそのまま呼ぶ）
function Invoke-Cargo {
    if ($env:JADE_CARGO_WRAPPER) { powershell -NoProfile -File $env:JADE_CARGO_WRAPPER @args } else { cargo @args }
}

# 版を変えた GPUI 版のビルドの置き場所。今のコミット（HEAD）を src に取り出し、target でビルドする。
# 前の回の作業ツリーとビルドを残して使い回す（vendor の gpui は場所が変わると作り直しになるため）。
# 消すときは git worktree remove --force target\dist-check\src のあとで target\dist-check を消す
$DistCache = Join-Path $DistRoot 'target\dist-check'

# HEAD を target\dist-check\src に取り出す。前の回の作業ツリーがあれば、変わったファイルだけを書き換える
# （書き換えなかったファイルの時刻が変わらないので、cargo が vendor の gpui などを作り直さない）
function Update-DistSource {
    $src = Join-Path $DistCache 'src'
    $head = git -C $DistRoot rev-parse HEAD
    if (Test-Path (Join-Path $src '.git')) {
        Invoke-Checked '版を変えてビルドする作業ツリーを HEAD にする' { git -C $src checkout --force --detach $head 2>&1 | Out-Host }
    } else {
        Remove-Item $src -Recurse -Force -ErrorAction SilentlyContinue
        & { $ErrorActionPreference = 'Continue'; git -C $DistRoot worktree prune }
        Invoke-Checked '版を変えてビルドする作業ツリー' { git -C $DistRoot worktree add --detach $src $head 2>&1 | Out-Host }
    }
    $src
}

# 今のコミット（HEAD）の GPUI 版を、版を $Version にしてビルドし、exe のパスを返す。この作業ツリーの Cargo.toml は変えず、
# target\release\jade-gpui.exe（E2E などが使う）も上書きしない。未コミットの変更は入らない
function Build-GpuiAt([string]$Version) {
    if (-not (Test-VersionText $Version)) { throw "版の指定が正しくありません: $Version（1.2.3 の形）" }
    if (git -C $DistRoot status --porcelain) { Write-Host '注意: 未コミットの変更があります。ビルドするのはコミット（HEAD）の中身です' }
    $src = Update-DistSource
    Set-CargoVersion $Version (Join-Path $src 'apps\jade-gpui\Cargo.toml')
    $saved = $env:CARGO_TARGET_DIR
    $env:CARGO_TARGET_DIR = Join-Path $DistCache 'target'
    try {
        # 版を変えると Cargo.lock を書き直すため、cargo が crates.io の索引を取りに行く。外に出ないよう --offline にする
        Invoke-Checked "GPUI 版 $Version のビルド" { Invoke-Cargo build --release --offline -p jade-gpui --manifest-path (Join-Path $src 'Cargo.toml') | Out-Host }
    } finally { $env:CARGO_TARGET_DIR = $saved }
    # 次のビルドで書き換わらないよう、版ごとの名前で写す
    $out = Join-Path $DistCache "jade-gpui-$Version.exe"
    Copy-Item (Join-Path $DistCache 'target\release\jade-gpui.exe') $out -Force
    $out
}

# 外のコマンドを実行し、失敗したら止める
function Invoke-Checked([string]$What, [scriptblock]$Block) {
    # cargo は進み具合を stderr に書く。Windows PowerShell 5.1 は、呼び出し元が stderr をつないでいると
    # それをエラーとして扱うので、この中だけ止めないようにし、成否は終了コードで見る
    $ErrorActionPreference = 'Continue'
    & $Block
    if ($LASTEXITCODE -ne 0) { throw "$What が失敗しました（終了コード $LASTEXITCODE）" }
}

# $Stage（中は "<製品名>.exe" とその仲間）から、インストーラー（<製品名>-Setup-<版>.exe）と zip（<製品名>-<版>-win.zip）を
# $OutDir に作り、2 つのパスを返す。
#   Electron 版 Jade と同じ版の electron-builder（tools/dist/node_modules）と、Electron 版の package.json の build から写した設定
#   （tools/dist/installer.json: appId・productName・nsis・artifactName）で作る。だから、インストール先・アンインストールの登録のキー
#   （appId から作る GUID）・ショートカット・アンインストーラー・古い版の消し方・動いている Jade の止め方が、Electron 版のインストーラーと同じになる
#   （何を書くかは docs/distribution.md の「Electron 版のインストーラーが書くもの」）。写した値が Electron 版とずれていないかは、
#   tools/installer-config.test.mjs が比べる。非公開の Electron 版のリポジトリが無い CI でも作れる。
#   GPUI 版には、動いている Jade の止め方を直したもの（installer.nsh）を足す。
#   -Test: 試験用の別名（製品名 JadeTest、appId に .test を足す）。本物の Jade の登録・インストール先・ショートカットに触れない
#   -ElectronRole: check.ps1 の Electron 版の役。本物の Electron 版のインストーラーと同じく、installer.nsh を足さない
function New-JadeInstaller([string]$Stage, [string]$Version, [string]$OutDir, [switch]$Test, [switch]$ElectronRole) {
    $cli = Resolve-ElectronBuilder
    $pkg = Get-Content (Join-Path $PSScriptRoot 'installer.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $product = $pkg.productName
    $appId = $pkg.appId
    if ($product -ne $RealProduct) { throw "installer.json の製品名が $RealProduct ではありません（$product）。tools/dist/common.ps1 の RealProduct を確かめてください" }
    if ($Test) { $product = $TestProduct; $appId = "$appId.test" }
    if (-not (Test-Path (Join-Path $Stage "$product.exe"))) { throw "$Stage に $product.exe がありません" }

    $nsis = [ordered]@{}
    foreach ($p in $pkg.nsis.PSObject.Properties) { $nsis[$p.Name] = $p.Value }
    # elevate.exe は、全員向け（perMachine）に入れ直すときに electron-updater が使うもの。Jade は利用者ごとに入れ、
    # electron-updater も使わないので入れない（入れようとすると、Electron の resources フォルダが無い GPUI 版で止まる）
    $nsis.packElevateHelper = $false
    if (-not $ElectronRole) {
        if ($nsis.Contains('include')) { throw "installer.json の nsis に include があります（$($nsis.include)）。tools/dist/installer.nsh と合わせ方を決めてください" }
        $nsis.include = Join-Path $PSScriptRoot 'installer.nsh'
    }
    $config = [ordered]@{
        appId           = $appId
        productName     = $product
        # electron-builder は、作る物が Electron でなくても版の数を要る（--prepackaged なので Electron は取ってこない）
        electronVersion = $pkg.electronVersion
        directories     = [ordered]@{ output = $OutDir }
        win             = [ordered]@{
            target                 = @('nsis', 'zip')
            icon                   = (Join-Path $DistRoot 'apps\jade-gpui\assets\icon.ico')
            # exe の版とアイコンは build.rs が埋め込んだものを使う（書き換えない）。署名は dist.ps1 が先に済ませる
            signAndEditExecutable  = $false
            artifactName           = $pkg.win.artifactName
        }
        nsis            = $nsis
    }
    # electron-builder は、プロジェクトのフォルダの package.json を読む。一時のフォルダに作る
    $project = Join-Path ([IO.Path]::GetTempPath()) "jade-installer-$([guid]::NewGuid().ToString('N'))"
    New-Item -ItemType Directory -Force $project | Out-Null
    try {
        $meta = [ordered]@{
            name        = $product.ToLowerInvariant()
            version     = $Version
            # 説明の文（ショートカットの説明・アンインストールの登録の Comments・インストーラーの exe のプロパティ）は英語を既定にし、
            # 日本語の Windows では installer.nsh が今までの日本語に書き直す。Electron 版の役は、本物と同じ日本語だけ
            description = if ($ElectronRole) { $pkg.description } else { $pkg.descriptionEn }
            author      = $pkg.author
            build       = $config
        }
        [IO.File]::WriteAllText((Join-Path $project 'package.json'), ($meta | ConvertTo-Json -Depth 10), $Utf8NoBom)
        Invoke-Checked 'electron-builder（インストーラーと zip を作る）' {
            node $cli --win --x64 --prepackaged $Stage --projectDir $project | Out-Host
        }
    } finally {
        Remove-Item $project -Recurse -Force -ErrorAction SilentlyContinue
    }
    $installer = Join-Path $OutDir (Get-InstallerName $Version $product)
    $zip = Join-Path $OutDir (Get-ZipName $Version $product)
    foreach ($f in $installer, $zip) { if (-not (Test-Path $f)) { throw "electron-builder の後に $f がありません" } }
    $installer
    $zip
}
