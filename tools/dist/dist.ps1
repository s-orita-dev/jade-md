# 配るインストーラーと zip を作る（共有フォルダには置かない。置くのは release.ps1）。
#   1. release 版をビルドする（アイコンと版は build.rs が exe に埋め込む）。ビルドの名前は jade-gpui.exe のまま
#      （E2E などの道具が target\release\jade-gpui.exe に頼っているため）。配る物を作るときに Jade.exe にする
#   2. exe の版が、作る版（-Version か Cargo.toml の版）と同じかを確かめる
#   3. 証明書があれば exe に署名する（環境変数 CSC_LINK・CSC_KEY_PASSWORD。Electron 版の build/dist.js と同じ名前。
#      インストーラーとアンインストーラーは electron-builder が同じ環境変数で署名する）
#   4. Electron 版と同じ electron-builder の NSIS で、Jade-Setup-<版>.exe と Jade-<版>-win.zip を <target>\dist に作り、
#      2 つのパスを出す（最後の行がインストーラー）。assets は exe に埋め込んであるので、中身は Jade.exe と、
#      ライセンスのファイル 2 つ（LICENSE.txt と、tools\third-party-licenses.mjs が作る THIRD-PARTY-LICENSES.txt）
#   5. -PlaceIn があれば、そのフォルダにインストーラーを写し、Jade-latest.json を書く（試すときの「更新の確認先」を作る）
#
#   .\tools\dist\dist.ps1                         # Cargo.toml の版で、本物の名前（Jade）で作る
#   .\tools\dist\dist.ps1 -Version 2.0.0          # 版を 2.0.0 にして作る（Cargo.toml は変えない。HEAD をビルドする）
#   .\tools\dist\dist.ps1 -Version 2.0.0 -PlaceIn D:\JadeUpdateTest   # 試す「更新の確認先」を作る
#   .\tools\dist\dist.ps1 -Test                   # 試験用の別名（JadeTest。check.ps1 が使う）
#
#   2 段に分けるとき（CI の署名。.github/workflows/release.yml）: 1〜3 だけ（-StageOnly）と、4 だけ（-FromStage）
#   .\tools\dist\dist.ps1 -StageOnly -OutDir D:\out        # ビルドして、stage フォルダ（Jade.exe とライセンスのファイル 2 つ）を作り、そのパスを出して終わる
#   .\tools\dist\dist.ps1 -FromStage D:\out\stage-Jade-2.0.0 -OutDir D:\out   # ビルドせず、その stage から包む（stage の Jade.exe は署名済みでよい）
param(
    # 置くフォルダ。既定は cargo の target の下の dist
    [string]$OutDir = '',
    # 試験用の別名で作る（製品名 JadeTest、appId は本物の後ろに .test）
    [switch]$Test,
    # 作る版。Cargo.toml の版と違えば、今のコミット（HEAD）を target\dist-check で版を変えてビルドする（Cargo.toml は変えない）
    [string]$Version = '',
    # ビルドを済ませた exe を使う（check.ps1 が渡す）。無ければここでビルドする
    [string]$Exe = '',
    # 試すときの「更新の確認先」にするフォルダ。インストーラーを写し、Jade-latest.json を書く。共有フォルダ（release.ps1 の置き場所）は受け付けない
    [string]$PlaceIn = '',
    # stage フォルダを作るところで終わる（包まない）。作った stage のパスだけを出す。署名を外のステップ（SignPath）に任せるときの前半
    [switch]$StageOnly,
    # ビルドせず、この stage フォルダ（Jade.exe とライセンスのファイル 2 つ）から包む。stage の Jade.exe の版は確かめる。署名はしない（済んでいる前提）。後半
    [string]$FromStage = ''
)
. (Join-Path $PSScriptRoot 'common.ps1')

$cargoVersion = Get-CargoVersion
if (-not $Version) { $Version = $cargoVersion }
if (-not (Test-VersionText $Version)) { throw "版の指定が正しくありません: $Version（1.2.3 の形）" }
$product = if ($Test) { $TestProduct } else { $RealProduct }
if ($StageOnly -and $FromStage) { throw '-StageOnly と -FromStage は一緒に使えません（前半と後半です）' }
if ($StageOnly -and $PlaceIn) { throw '-StageOnly は包まないので、-PlaceIn は使えません。-FromStage の回に付けてください' }
if ($FromStage -and $Exe) { throw '-FromStage はビルドしないので、-Exe は使えません' }
if ($FromStage -and -not (Test-Path (Join-Path $FromStage "$product.exe"))) { throw "-FromStage の $FromStage に $product.exe がありません" }

# 置く前に確かめる（時間のかかるビルドより先に止める）。共有フォルダに置くのは、テストなどの関門を通す release.ps1 だけ
if ($PlaceIn) {
    $share = try { Resolve-ShareDir '' } catch { $null }
    $full = { param($p) [IO.Path]::GetFullPath($p).TrimEnd('\') }
    if ($share -and (& $full $share) -eq (& $full $PlaceIn)) {
        throw "-PlaceIn が共有フォルダ（$share）です。共有フォルダに置くのは release.ps1 です"
    }
    if (Test-Path (Join-Path $PlaceIn $LatestName)) {
        $old = Read-Latest $PlaceIn
        Write-Output "$PlaceIn の $LatestName（$($old.version)）を書き換えます"
    }
}

# 包む道具（electron-builder）を、時間のかかるビルドより先に、できている物を消す前に用意する（無ければ npm ci）。
# 引数の確かめ（上）より後に置く。断る呼び出しで npm ci を走らせないため（関門 ④ の test-dist で、
# 断られる -PlaceIn の呼び出しが npm ci を走らせ、%TEMP% に node-compile-cache を残した。2026-12-12）
if (-not $StageOnly) { $null = Resolve-ElectronBuilder }

# CARGO_TARGET_DIR を変えていても、cargo に聞けば target の場所が分かる。Windows PowerShell 5.1 の ConvertFrom-Json は
# このワークスペースの metadata を読めないことがある（check.ps1 の作業ツリーで ArgumentException）ので、要る値だけを取り出す
$meta = (cargo metadata --format-version 1 --no-deps --manifest-path (Join-Path $DistRoot 'Cargo.toml')) -join ''
$m = [regex]::Match($meta, '"target_directory":("(?:[^"\\]|\\.)*")')
if (-not $m.Success) { throw 'cargo metadata から target の場所を読めません' }
$target = $m.Groups[1].Value | ConvertFrom-Json
if (-not $OutDir) { $OutDir = Join-Path $target 'dist' }

# exe の版が、作る版と同じかを確かめる（ビルドした exe も、署名のステップから戻ってきた stage の exe も）
function Assert-ExeVersion([string]$Path) {
    $built = (Get-Item $Path).VersionInfo.ProductVersion
    if ($built -ne $Version) { throw "exe の版（$built）が作る版（$Version）と違います。build.rs で版を埋め込めていません（$Path）" }
}

if ($FromStage) {
    # 後半: ビルドも署名もしない。stage の中身を確かめて、そのまま包む（stage は呼んだ側の物なので消さない）
    $stage = (Resolve-Path $FromStage).Path
    Assert-ExeVersion (Join-Path $stage "$product.exe")
    foreach ($n in $LicenseName, $NoticeName) {
        if (-not (Test-Path (Join-Path $stage $n))) { throw "-FromStage の $stage に $n がありません" }
    }
} else {
    if (-not $Exe) {
        if ($Version -ne $cargoVersion) {
            $Exe = Build-GpuiAt $Version
        } else {
            Invoke-Checked 'release 版のビルド' { Invoke-Cargo build --release -p jade-gpui --manifest-path (Join-Path $DistRoot 'Cargo.toml') }
            $Exe = Join-Path $target 'release\jade-gpui.exe'
        }
    }
    Assert-ExeVersion $Exe

    # 作業用の場所に exe を写してから署名・包む（target の exe は、次のビルドで書き換わるため）
    $stage = Join-Path $OutDir "stage-$product-$Version"
    Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force $stage | Out-Null
    $staged = Join-Path $stage "$product.exe"
    Copy-Item $Exe $staged

    # ライセンスのファイルを exe の隣に入れる。exe には、第三者のクレートと、Mermaid・KaTeX の部品が入っていて、
    # どれも、配るときにライセンスの文を付けるよう求めている。一覧は、今のソースから毎回作る（リポジトリには入れない）
    Invoke-Checked '第三者のライセンスの一覧' {
        node (Join-Path $DistRoot 'tools\third-party-licenses.mjs') write (Join-Path $stage $NoticeName) --app-version $Version | Out-Host
    }
    Copy-Item (Join-Path $DistRoot 'LICENSE') (Join-Path $stage $LicenseName)

    if ($env:CSC_LINK) {
        $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
            Sort-Object FullName | Select-Object -Last 1
        if (-not $signtool) { throw 'signtool.exe が見つかりません（Windows SDK を入れてください）' }
        Write-Output '証明書があるので、署名します'
        # タイムスタンプのサーバーは、electron-builder の既定と同じ DigiCert（JADE_SIGN_TIMESTAMP で変えられる）
        $ts = if ($env:JADE_SIGN_TIMESTAMP) { $env:JADE_SIGN_TIMESTAMP } else { 'http://timestamp.digicert.com' }
        Invoke-Checked '署名' { & $signtool.FullName sign /f $env:CSC_LINK /p $env:CSC_KEY_PASSWORD /fd sha256 /tr $ts /td sha256 $staged }
    } else {
        Write-Output '証明書が無いので、署名せずに作ります（CSC_LINK・CSC_KEY_PASSWORD で署名できます）'
    }

    if ($StageOnly) {
        # 前半だけ。署名は、外のステップ（SignPath など）が stage の Jade.exe に行い、-FromStage で包む
        Write-Output $stage
        return
    }
}

foreach ($name in (Get-InstallerName $Version $product), (Get-ZipName $Version $product)) {
    Remove-Item (Join-Path $OutDir $name) -Force -ErrorAction SilentlyContinue
}
$made = New-JadeInstaller -Stage $stage -Version $Version -OutDir $OutDir -Test:$Test
if (-not $FromStage) { Remove-Item $stage -Recurse -Force }

if ($PlaceIn) {
    New-Item -ItemType Directory -Force $PlaceIn | Out-Null
    Copy-Item $made[0] $PlaceIn -Force
    Write-Latest $PlaceIn $Version '' $product
    Write-Output "置きました（試す更新の確認先）: $(Join-Path $PlaceIn (Split-Path $made[0] -Leaf)) と $(Join-Path $PlaceIn $LatestName)"
}
$made[1]
$made[0]
