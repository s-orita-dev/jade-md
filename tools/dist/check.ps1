# 配り方を、一時フォルダと試験用の別名（JadeTest）だけで通して確かめる。
#   本物の Jade（インストール先・登録・ショートカット・%APPDATA%\Jade）と本物の共有フォルダには、読むのも書くのもしない。
#   ウィンドウは画面に出さない（インストーラーもアプリも、Windows の別のデスクトップで動かす。hidden-desktop.ps1）。
#   今のコミット（HEAD）を一時の作業ツリーに取り出し、版を変えて GPUI 版を 2 つビルドする（この作業ツリーの版は上げない）。
#
#   版の役: Electron 版 1.1.0（古い版）→ GPUI 版 2.0.0 → GPUI 版 2.0.1 → Electron 版 2.0.2（戻し）
#   Electron 版の役は、Electron 版 Jade と同じ Electron と同じ electron-builder の設定で作り、中のアプリだけを
#   起動の記録を残して終わるもの（electron-role\main.js）にする。Electron 版の更新の判断は、本物の main/updates.js を
#   node で動かして決める（electron-update.js）。
#
#   1. 古い版の役（Electron 版 1.1.0）を静かに入れる
#   2. Electron 版の更新が起こすのと同じ引数で GPUI 版 2.0.0 を入れる（--force-run あり・なしの 2 回）。
#      インストール先・登録・ショートカット・アンインストーラー・Electron 版のファイルが残っていないこと・
#      GPUI 版が起動すること・古い版の役のデータを引き継ぐこと・動いている Electron 版を止めて入れることを見る
#   3. GPUI 版 2.0.0 → 2.0.1（終了のときに入れ替える）と、動いている GPUI 版を --force-run のインストーラーで入れ替える（今すぐ再起動の形）
#   4. 戻し: GPUI 版 2.0.1 → Electron 版 2.0.2。Electron 版のデータがそのまま残っていること
#   5. アンインストール（GPUI 版のアンインストーラー・Electron 版のアンインストーラー）。データは残る
#   6. 壊れた場合: インストーラーが途中で止まった・Jade-latest.json が壊れている・ファイル名が形に合わない・共有フォルダに届かない
#   最後に、試験用の物（インストール先・登録・ショートカット・インストーラーの写し）を消し、残っていないことを確かめる。
#
#   GPUI 版のビルドは target\dist-check に残す（確かめ用の作業ツリー src と、ビルドの target）。2 回目からは変わった所だけを
#   作り直す。消すときは git worktree remove --force target\dist-check\src のあとで target\dist-check を消す
#
#   .\tools\dist\check.ps1       # 初回は GPUI 版のビルドに 10 分ほどかかる
param(
    # 終わっても一時フォルダ（データ・共有フォルダの代わり）を消さない（調べるとき）。試験用の登録などは必ず消す
    [switch]$Keep
)
. (Join-Path $PSScriptRoot 'common.ps1')
. (Join-Path $PSScriptRoot 'hidden-desktop.ps1')
. (Join-Path $PSScriptRoot 'jadetest.ps1')

$repo = $DistRoot
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$tmp = Join-Path $env:TEMP "jade-dist-check-$stamp"
$share = Join-Path $tmp 'share'
$installDir = Join-Path $tmp "Programs\$TestProduct"
$appData = Join-Path $tmp 'AppData'
$localAppData = Join-Path $tmp 'LocalAppData'
$vault = Join-Path $tmp 'Vault'
$probeDir = Join-Path $tmp 'probe'
$roleLog = Join-Path $tmp 'electron-role.jsonl'
$evidence = Join-Path $repo ".audit\dist-check\$stamp"
$build = Join-Path $tmp 'build'
$exe = Join-Path $installDir "$TestProduct.exe"
$jade = Resolve-JadeRepo
$places = Get-TestPlaces
$failures = New-Object Collections.Generic.List[string]

$eOld, $g0, $g1, $eNew = '1.1.0', '2.0.0', '2.0.1', '2.0.2'

function Confirm-That([bool]$Ok, [string]$What) {
    # 関数の戻り値に混ざらないよう、画面に直接書く
    if ($Ok) { Write-Host "  ok: $What" } else { Write-Host "  NG: $What"; $failures.Add($What) }
}

# 条件を満たすまで 0.2 秒ごとに見る。満たした値を返す。時間切れなら $null
function Wait-For([scriptblock]$Cond, [int]$Sec = 30) {
    $deadline = (Get-Date).AddSeconds($Sec)
    while ((Get-Date) -lt $deadline) {
        $v = & $Cond
        if ($v) { return $v }
        Start-Sleep -Milliseconds 200
    }
    $null
}

# --- 作る ---

# 今のコミット（HEAD）の GPUI 版を、版を変えてビルドし（common.ps1 の Build-GpuiAt）、試験用の別名で包む
function Build-Gpui([string]$Version) {
    $built = Build-GpuiAt $Version
    Invoke-Checked "GPUI 版 $Version のインストーラー" {
        powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'dist.ps1') -Test -Version $Version -Exe $built -OutDir $build
    }
}

function Build-ElectronRole([string]$Version) {
    $stage = Join-Path $build "electron-role-$Version"
    Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
    Copy-Item (Join-Path $jade 'node_modules\electron\dist') $stage -Recurse
    Rename-Item (Join-Path $stage 'electron.exe') "$TestProduct.exe"
    Remove-Item (Join-Path $stage 'resources\default_app.asar') -Force
    $app = New-Item -ItemType Directory -Force (Join-Path $stage 'resources\app')
    Copy-Item (Join-Path $PSScriptRoot 'electron-role\main.js') $app
    $pkg = [ordered]@{ name = 'jadetest-role'; productName = $TestProduct; version = $Version; main = 'main.js' }
    [IO.File]::WriteAllText((Join-Path $app 'package.json'), ($pkg | ConvertTo-Json), $Utf8NoBom)
    New-JadeInstaller -Stage $stage -Version $Version -OutDir $build -Test -ElectronRole | Out-Null
    Remove-Item $stage -Recurse -Force
}

# --force-run のとき、インストーラーはスタートメニューのショートカットを Explorer から開く（common.nsh の StartApp）。
# Explorer から起きたアプリは、隠したデスクトップでも一時の APPDATA でもなく、ユーザーの画面で本物の %APPDATA% を使ってしまう。
# そこで、はじめて入れた直後にショートカットの先と AppUserModelID を確かめてから、先を「起こされた引数を書いて終わる exe」に
# 向け、確かめの終わりまでそのままにする（GPUI 版が誤って --force-run を付けても、ユーザーの画面には何も出ない）。
# その後に入れ替えたときは、ショートカットのバイト列が向けたときのままかを見る（インストーラーが作り直していない）
function New-LaunchProbe {
    New-Item -ItemType Directory -Force $probeDir | Out-Null
    $log = Join-Path $probeDir 'launch-probe.log'
    $code = @"
using System; using System.IO;
public static class LaunchProbe {
    public static void Main(string[] a) { File.AppendAllText(@"$log", string.Join(" ", a) + Environment.NewLine); }
}
"@
    Add-Type -TypeDefinition $code -OutputAssembly (Join-Path $probeDir 'launch-probe.exe') -OutputType WindowsApplication
}

# はじめて入れた直後に呼ぶ: ショートカットを確かめてから、先を記録用の exe に向ける
function Protect-StartMenu([string]$Kind) {
    $lnk = Read-Shortcut $places.StartMenu
    Confirm-That ($lnk.Target -eq $exe -and $lnk.Aumid -eq $places.AppId) "スタートメニューのショートカットの先が $exe、AppUserModelID が $($places.AppId)（$($lnk.Target) / $($lnk.Aumid)）"
    # 説明の文は Windows の表示言語に従う（installer.nsh）。NSIS と同じく、日本語なら日本語、ほかは英語
    $desc = Get-Content (Join-Path $PSScriptRoot 'installer.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $want = if ($Kind -eq 'electron' -or (Get-UICulture).LCID -eq 1041) { $desc.description } else { $desc.descriptionEn }
    # WScript.Shell は説明を ANSI で読むので、「—」が「?」になる
    Confirm-That ($lnk.Description.Replace('?', '—') -eq $want) "ショートカットの説明が「$want」（$($lnk.Description)）"
    $sh = New-Object -ComObject WScript.Shell
    $l = $sh.CreateShortcut($places.StartMenu)
    $l.TargetPath = Join-Path $probeDir 'launch-probe.exe'
    $l.Save()
    $script:probeLnk = [IO.File]::ReadAllBytes($places.StartMenu)
}

# $Block を動かし、その間にショートカットから起こされた引数（無ければ空）を返す。起こされるまで最大 $Sec 秒待つ
function Use-LaunchProbe([scriptblock]$Block, [int]$Sec = 20) {
    $log = Join-Path $probeDir 'launch-probe.log'
    Remove-Item $log -ErrorAction SilentlyContinue
    & $Block
    Wait-For { if (Test-Path $log) { Get-Content $log } } $Sec
}

# --- 動かす ---

function Invoke-Installer([string]$Setup, [string]$Arguments, [int]$TimeoutSec = 120) {
    Invoke-OnDesktop $desk "`"$Setup`" $Arguments" $TimeoutSec
}

# Electron 版の更新の判断（本物の main/updates.js）。戻り値は electron-update.js の JSON
function Invoke-ElectronUpdate([string]$Current, [switch]$Relaunch) {
    $ud = Join-Path $tmp 'electron-userData'
    $a = @((Join-Path $PSScriptRoot 'electron-update.js'), $jade, $share, $Current, $ud)
    if ($Relaunch) { $a += '--relaunch' }
    (node @a) | ConvertFrom-Json
}

function Publish-Test([string]$Version, [string]$Withdrawn = '') {
    Copy-Item (Join-Path $build (Get-InstallerName $Version $TestProduct)) $share -Force
    Write-Latest $share $Version $Withdrawn $TestProduct
}

function Get-StateFile { Join-Path $tmp 'state.json' }
function Read-State {
    $f = Get-StateFile
    if (-not (Test-Path $f)) { return $null }
    try { [IO.File]::ReadAllText($f, [Text.Encoding]::UTF8) | ConvertFrom-Json } catch { $null }
}

# インストール先の exe（GPUI 版）を、隠したデスクトップで、一時の APPDATA で起こす。一覧を読み終えるまで待ってプロセス ID を返す。
# $SlowQuit を渡すと、終わる所で 10 秒待ってから、そのファイルを書く（終わるのが遅い PC のまね。main.rs の JADE_DIST_CHECK_SLOW_QUIT）
function Start-Gpui([string]$SlowQuit = '') {
    Remove-Item (Get-StateFile) -ErrorAction SilentlyContinue
    $saved = $env:APPDATA, $env:LOCALAPPDATA, $env:JADE_E2E_STATE, $env:JADE_DIST_CHECK_SLOW_QUIT
    try {
        $env:APPDATA = $appData
        $env:LOCALAPPDATA = $localAppData
        $env:JADE_E2E_STATE = Get-StateFile
        $env:JADE_DIST_CHECK_SLOW_QUIT = $SlowQuit
        $id = Start-OnDesktop $desk "`"$exe`""
    } finally { $env:APPDATA, $env:LOCALAPPDATA, $env:JADE_E2E_STATE, $env:JADE_DIST_CHECK_SLOW_QUIT = $saved }
    $s = Wait-For { $s = Read-State; if ($s -and $s.ready) { $s } } 30
    Confirm-That ([bool]$s) 'GPUI 版が起動して一覧を読んだ'
    Confirm-That ((Get-VisibleWindowCount $id) -eq 0) 'GPUI 版の窓がユーザーの画面に出ていない'
    $id
}

# 閉じる操作（× と同じ WM_CLOSE）で終わらせる。設定の「× を押したとき」は「終了する」にしてある
function Stop-Gpui([int]$Id) {
    $sent = Wait-For { Close-AppWindow $desk $Id 'Jade' } 10
    $gone = Wait-For { -not (Get-Process -Id $Id -ErrorAction SilentlyContinue) } 20
    Confirm-That ($sent -and $gone) 'GPUI 版が閉じる操作で終わった'
    if (-not $gone) { Stop-Process -Id $Id -Force -ErrorAction SilentlyContinue }
}

# GPUI 版が終わるときに起こしたインストーラー（%APPDATA%\jade-gpui\updates の写し）が終わるのを待つ
function Wait-UpdateInstaller([string]$Version) {
    $copy = Join-Path $appData "jade-gpui\updates\$(Get-InstallerName $Version $TestProduct)"
    $done = Wait-For {
        $running = Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($copy)) -ErrorAction SilentlyContinue
        (-not $running) -and ((Get-InstalledVersion) -eq $Version)
    } 120
    Confirm-That ([bool]$done) "終わるときに起きたインストーラーで $Version になった"
}

# 今の知らせが更新の知らせか（隠したデスクトップではトレイに常駐できず、その知らせが出ることがあるので、空かどうかでは見ない）
function Test-UpdateNotice { $n = (Read-State).notice; if ($n) { Write-Host "    （知らせ: $n）" }; $n -match '新しい版|更新' }

function Get-InstalledVersion { (Get-ItemProperty $places.UninstallKey -ErrorAction SilentlyContinue).DisplayVersion }

# インストール先の中身（相対パス、並べたもの）
function Get-InstalledFiles {
    if (-not (Test-Path $installDir)) { return @() }
    @(Get-ChildItem $installDir -Recurse -File | ForEach-Object { $_.FullName.Substring($installDir.Length + 1) } | Sort-Object)
}

# Electron 版のデータ（一時の APPDATA の Jade）の中身の指紋。GPUI 版が書き換えていないことを見る
function Get-ElectronDataPrint {
    $d = Join-Path $appData 'Jade'
    (Get-ChildItem $d -Recurse -File | Sort-Object FullName | ForEach-Object {
        "$($_.FullName.Substring($d.Length)) $((Get-FileHash $_.FullName -Algorithm SHA256).Hash)"
    }) -join "`n"
}

# Electron 版の役を入れたときにインストール先にあるはずのファイル（Build-ElectronRole の中身と、アンインストーラー）
function Get-ElectronRoleFiles {
    $rt = Join-Path $jade 'node_modules\electron\dist'
    $list = @(Get-ChildItem $rt -Recurse -File | ForEach-Object { $_.FullName.Substring($rt.Length + 1) } |
            Where-Object { $_ -ne 'electron.exe' -and $_ -ne 'resources\default_app.asar' })
    $list += "$TestProduct.exe", 'resources\app\main.js', 'resources\app\package.json', "Uninstall $TestProduct.exe"
    @($list | Sort-Object)
}

# インストール先の Electron 版の役を、隠したデスクトップで起こす（起動の記録を残して終わる）。記録した版を返す
function Invoke-ElectronRole {
    Remove-Item $roleLog -ErrorAction SilentlyContinue
    $saved = $env:JADE_DIST_CHECK_LOG, $env:JADE_DIST_CHECK_DATA
    try {
        $env:JADE_DIST_CHECK_LOG = $roleLog
        $env:JADE_DIST_CHECK_DATA = Join-Path $tmp 'electron-role-data'
        [void](Invoke-OnDesktop $desk "`"$exe`"" 60)
    } finally { $env:JADE_DIST_CHECK_LOG, $env:JADE_DIST_CHECK_DATA = $saved }
    if (Test-Path $roleLog) { ((Get-Content $roleLog -Encoding UTF8 | Select-Object -Last 1) | ConvertFrom-Json).version }
}

# 入れた後の形を見る: 登録・インストール先・アンインストーラー・ショートカット
function Confirm-Installed([string]$Version, [string]$Kind) {
    $u = Get-ItemProperty $places.UninstallKey -ErrorAction SilentlyContinue
    $i = Get-ItemProperty $places.InstallKey -ErrorAction SilentlyContinue
    Confirm-That ($u.DisplayVersion -eq $Version -and $u.DisplayName -eq "$TestProduct $Version") "アンインストールの登録が $TestProduct $Version"
    Confirm-That ($i.InstallLocation -eq $installDir) 'インストール先が前と同じ（登録の InstallLocation）'
    Confirm-That ($u.UninstallString -eq "`"$installDir\Uninstall $TestProduct.exe`" /currentuser") 'アンインストールの文が同じ'
    $files = Get-InstalledFiles
    if ($Kind -eq 'gpui') {
        $want = @("$TestProduct.exe", $LicenseName, $NoticeName, "Uninstall $TestProduct.exe") | Sort-Object
        Confirm-That (($files -join '|') -eq ($want -join '|')) "インストール先が $TestProduct.exe・ライセンスのファイル 2 つ・アンインストーラーだけ（Electron 版のファイルが残っていない）: $($files -join ', ')"
        Confirm-That ((Get-Item $exe).VersionInfo.ProductVersion -eq $Version) "exe の版が $Version"
    } else {
        Confirm-That (($files -join '|') -eq ((Get-ElectronRoleFiles) -join '|')) "インストール先が Electron 版のファイル一式だけ（$($files.Count) 個。GPUI 版の物が残っていない）"
    }
    if ($script:probeLnk) {
        $same = (Test-Path $places.StartMenu) -and ([Convert]::ToBase64String([IO.File]::ReadAllBytes($places.StartMenu)) -eq [Convert]::ToBase64String($script:probeLnk))
        Confirm-That $same 'スタートメニューのショートカットが同じ名前のまま、中身も変わっていない（作り直していない）'
    }
    Confirm-That (-not (Test-Path $places.Desktop)) 'デスクトップのショートカットを作り直していない（入れ替えは利用者の配置を変えない）'
}

# 一時の APPDATA に、古い版の役（Electron 版）のデータを置く。GPUI 版は初めての起動でこれを引き継ぐ
function New-ElectronData {
    $d = New-Item -ItemType Directory -Force (Join-Path $appData 'Jade')
    $roots = @([ordered]@{ name = 'Vault'; dir = $vault })
    [IO.File]::WriteAllText((Join-Path $d 'roots.json'), (ConvertTo-Json -InputObject $roots), $Utf8NoBom)
    $ui = [ordered]@{
        prefs = [ordered]@{ updateDir = $share; closeAction = 'quit'; hotkey = ''; captureHotkey = '' }
        zoom  = 1.1
    }
    [IO.File]::WriteAllText((Join-Path $d 'ui-state.json'), ($ui | ConvertTo-Json -Depth 5), $Utf8NoBom)
    New-Item -ItemType Directory -Force (Join-Path $d 'history') | Out-Null
    [IO.File]::WriteAllText((Join-Path $d 'history\note.txt'), '履歴の印', $Utf8NoBom)
}

function Set-UpdateDir([string]$Dir) {
    $f = Join-Path $appData 'jade-gpui\ui-state.json'
    $s = [IO.File]::ReadAllText($f) | ConvertFrom-Json
    $s.prefs.updateDir = $Dir
    [IO.File]::WriteAllText($f, ($s | ConvertTo-Json -Depth 20), $Utf8NoBom)
}

function Install-ElectronFresh {
    Remove-TestInstall $installDir
    $script:probeLnk = $null
    Remove-Item (Join-Path $appData 'jade-gpui') -Recurse -Force -ErrorAction SilentlyContinue
    # はじめて入れる（静かに、決めた場所に）。デスクトップのショートカットは、ユーザーの画面に出るので作らない
    $code = Invoke-Installer (Join-Path $build (Get-InstallerName $eOld $TestProduct)) "/S --no-desktop-shortcut /D=$installDir"
    Confirm-That ($code -eq 0) "Electron 版の役 $eOld を入れた（終了コード $code）"
    Confirm-Installed $eOld 'electron'
    Protect-StartMenu 'electron'
    Confirm-That ((Invoke-ElectronRole) -eq $eOld) "Electron 版の役 $eOld が起動する"
}

# Electron 版の更新の判断で GPUI 版 2.0.0 を見つけ、Electron 版と同じ引数でインストーラーを起こす
function Invoke-TakeoverFromElectron([switch]$Relaunch) {
    Publish-Test $g0
    $found = Invoke-ElectronUpdate $eOld -Relaunch:$Relaunch
    $want = if ($Relaunch) { '/S --updated --force-run' } else { '/S --updated' }
    Confirm-That ($found.ok -and $found.version -eq $g0 -and -not $found.manual -and ($found.args -join ' ') -eq $want) "Electron 版の更新の判断が、GPUI 版 $g0 のインストーラーを「$want」で起こす（$($found | ConvertTo-Json -Compress)）"
    if (-not $found.ok) { throw 'Electron 版の更新の判断が GPUI 版を受け付けません' }
    $run = { $script:code = Invoke-Installer $found.installer ($found.args -join ' ') }
    if ($Relaunch) {
        $launched = Use-LaunchProbe $run
        Confirm-That (($launched -join ';') -eq '--updated') "入れ終わって、スタートメニューのショートカットから --updated で起こした（$($launched -join ';')）"
    } else {
        $launched = Use-LaunchProbe $run 5
        Confirm-That (-not $launched) "--force-run が無いときは起こさない（$($launched -join ';')）"
    }
    Confirm-That ($script:code -eq 0) "GPUI 版 $g0 のインストーラーが終わった（終了コード $script:code）"
    Confirm-Installed $g0 'gpui'
}

# --- ここから ---

$jadeStatus = git -C $jade status --short
if (git -C $repo status --porcelain) { Write-Output '注意: 未コミットの変更があります。確かめるのはコミット（HEAD）の中身です' }
$left = Get-TestLeftovers $installDir
if ($left) { Write-Output "前の確かめの試験用の物が残っているので消します: $($left -join ', ')"; Remove-TestInstall }

New-Item -ItemType Directory -Force $share, $build, $vault, $evidence, $appData, $localAppData | Out-Null
[IO.File]::WriteAllText((Join-Path $vault 'memo.md'), "# メモ`n", $Utf8NoBom)
$desk = New-HiddenDesktop
try {
    Write-Output '0. インストーラーを作る（試験用の別名）'
    Build-ElectronRole $eOld
    Build-ElectronRole $eNew
    Build-Gpui $g0
    Build-Gpui $g1
    New-LaunchProbe

    Write-Output "1. 古い版の役（Electron 版 $eOld）を静かに入れる"
    Install-ElectronFresh
    New-ElectronData
    $electronData = Get-ElectronDataPrint

    Write-Output "2a. Electron 版の更新（今すぐ再起動: /S --updated --force-run）で GPUI 版 $g0 に入れ替える"
    Invoke-TakeoverFromElectron -Relaunch
    $id = Start-Gpui
    $ui = [IO.File]::ReadAllText((Join-Path $appData 'jade-gpui\ui-state.json')) | ConvertFrom-Json
    Confirm-That ($ui.prefs.updateDir -eq $share -and $ui.prefs.closeAction -eq 'quit') 'Electron 版の設定（更新の確認先など）を引き継いだ'
    Confirm-That (@((Read-State).rows) -contains 'memo:Vault/memo.md') 'Electron 版の開くフォルダ（roots.json）の Vault を開いた'
    Confirm-That (-not (Test-UpdateNotice)) "最新（$g0）なので更新の知らせが出ない"
    Stop-Gpui $id
    Confirm-That ((Get-ElectronDataPrint) -eq $electronData) 'Electron 版のデータ（%APPDATA%\Jade）を書き換えていない'

    Write-Output "3. GPUI 版 $g0 → $g1（終了のときに入れ替える）"
    Publish-Test $g1
    # 終わるのが遅い PC のまね（終わる所で 10 秒）。インストーラーは --updated のとき数秒後に動いている Jade を止めるので、
    # 終わり切る前にインストーラーを起こしていると、印を書く前に止められる
    $slowMark = Join-Path $tmp 'slow-quit-done'
    $id = Start-Gpui $slowMark
    $s = Wait-For { $s = Read-State; if ($s.notice -like "*$g1*") { $s } } 30
    Confirm-That ($s.notice -like "新しい版（$g1）を用意しました*") "「新しい版（$g1）を用意しました」と知らせた（$($s.notice)）"
    Confirm-That (Test-Path (Join-Path $appData "jade-gpui\updates\$(Get-InstallerName $g1 $TestProduct)")) 'インストーラーを手元（%APPDATA%\jade-gpui\updates）に写した'
    Confirm-That ((Get-InstalledVersion) -eq $g0) '終わるまでは入れ替えない'
    $launched = Use-LaunchProbe { Stop-Gpui $id; Wait-UpdateInstaller $g1 } 5
    Confirm-That (-not $launched) "終了のときの入れ替えでは、入れた後に起こさない（$($launched -join ';')）"
    Confirm-That (Test-Path $slowMark) '終わるのが遅くても、終わり切ってからインストーラーを起こした（止められる前に終わりの処理を書き終えた）'
    Confirm-Installed $g1 'gpui'
    $id = Start-Gpui
    Confirm-That (-not (Test-UpdateNotice)) "入れ替えた後（$g1）は知らせない"
    $cleaned = Wait-For { -not (Test-Path (Join-Path $appData 'jade-gpui\updates')) } 10
    Confirm-That ([bool]$cleaned) '最新になったら手元のインストーラーを消す（Electron 版と同じ）'

    Write-Output "3b. 動いている GPUI 版 $g1 を、--force-run のインストーラーで入れ替える（今すぐ再起動の形）"
    $launched = Use-LaunchProbe { $script:code = Invoke-Installer (Join-Path $build (Get-InstallerName $g1 $TestProduct)) '/S --updated --force-run' }
    Confirm-That ($script:code -eq 0) "インストーラーが終わった（終了コード $script:code）"
    Confirm-That (-not (Get-Process -Id $id -ErrorAction SilentlyContinue)) 'インストーラーが、動いていた GPUI 版を終わらせた'
    Confirm-That (($launched -join ';') -eq '--updated') "入れ終わって --updated で起こした（$($launched -join ';')）"
    Confirm-Installed $g1 'gpui'

    Write-Output "4a. 手で戻す: 動いている GPUI 版 $g1 の上に、Electron 版 $eOld のインストーラーを直接（更新ではない形で）入れ直す"
    # docs/distribution.md の「本物の名前で試す」の戻し方。古い番号でも入る。更新ではないので、ショートカットは作り直される
    $id = Start-Gpui
    $code = Invoke-Installer (Join-Path $build (Get-InstallerName $eOld $TestProduct)) '/S --no-desktop-shortcut'
    Confirm-That ($code -eq 0) "Electron 版 $eOld のインストーラーが終わった（終了コード $code）"
    Confirm-That (-not (Get-Process -Id $id -ErrorAction SilentlyContinue)) '動いていた GPUI 版が止まった（GPUI 版のアンインストーラーが止める）'
    $script:probeLnk = $null
    Confirm-Installed $eOld 'electron'
    Protect-StartMenu 'electron'
    Confirm-That ((Invoke-ElectronRole) -eq $eOld) "Electron 版 $eOld が起動する"
    Confirm-That ((Get-ElectronDataPrint) -eq $electronData) 'Electron 版のデータがそのまま残っている'

    Write-Output "4b. 手で入れる: 動いている Electron 版 $eOld の上に、GPUI 版 $g1 のインストーラーを直接（更新ではない形で）入れる"
    $saved = $env:JADE_DIST_CHECK_LOG, $env:JADE_DIST_CHECK_DATA, $env:JADE_DIST_CHECK_STAY
    try {
        $env:JADE_DIST_CHECK_LOG = $roleLog
        $env:JADE_DIST_CHECK_DATA = Join-Path $tmp 'electron-role-data'
        $env:JADE_DIST_CHECK_STAY = '120'
        Remove-Item $roleLog -ErrorAction SilentlyContinue
        $running = Start-OnDesktop $desk "`"$exe`""
    } finally { $env:JADE_DIST_CHECK_LOG, $env:JADE_DIST_CHECK_DATA, $env:JADE_DIST_CHECK_STAY = $saved }
    Confirm-That ([bool](Wait-For { Test-Path $roleLog } 30)) 'Electron 版の役が動いている'
    $code = Invoke-Installer (Join-Path $build (Get-InstallerName $g1 $TestProduct)) '/S --no-desktop-shortcut'
    Confirm-That ($code -eq 0) "GPUI 版 $g1 のインストーラーが終わった（終了コード $code）"
    Confirm-That (-not (Get-Process -Id $running -ErrorAction SilentlyContinue)) 'インストーラーが、動いていた Electron 版を止めた'
    $script:probeLnk = $null
    Confirm-Installed $g1 'gpui'
    Protect-StartMenu 'gpui'
    $id = Start-Gpui
    Confirm-That (-not (Test-UpdateNotice)) "最新（$g1）なので更新の知らせが出ない"
    Stop-Gpui $id

    Write-Output "4. 戻し: GPUI 版 $g1 → Electron 版 $eNew"
    Publish-Test $eNew
    $id = Start-Gpui
    $s = Wait-For { $s = Read-State; if ($s.notice -like "*$eNew*") { $s } } 30
    Confirm-That ($s.notice -like "新しい版（$eNew）を用意しました*") "GPUI 版が Electron 版 $eNew を新しい版として用意した（$($s.notice)）"
    $launched = Use-LaunchProbe { Stop-Gpui $id; Wait-UpdateInstaller $eNew } 5
    Confirm-That (-not $launched) "終了のときの戻しでは、入れた後に起こさない（$($launched -join ';')）"
    Confirm-Installed $eNew 'electron'
    Confirm-That ((Invoke-ElectronRole) -eq $eNew) "Electron 版 $eNew が起動する"
    Confirm-That ((Get-ElectronDataPrint) -eq $electronData) 'Electron 版のデータがそのまま残っている（戻った Electron 版がそのまま使える）'

    Write-Output '5a. アンインストール（Electron 版のアンインストーラー）。データは残る'
    Remove-TestInstall $installDir
    Confirm-That (-not (Get-TestLeftovers $installDir)) "登録・ショートカット・インストール先が消えた: $(Get-TestLeftovers $installDir)"
    Confirm-That ((Get-ElectronDataPrint) -eq $electronData -and (Test-Path (Join-Path $appData 'jade-gpui\ui-state.json'))) 'データ（%APPDATA%\Jade・%APPDATA%\jade-gpui）は残っている'

    Write-Output "2b. もう一度 Electron 版 $eOld を入れ、Electron 版の更新（終了のとき: /S --updated）で GPUI 版 $g0 に入れ替える"
    Install-ElectronFresh
    # 動いている Electron 版（記録した後 120 秒動いたままの役）を、インストーラーが止めてから入れ替える
    $saved = $env:JADE_DIST_CHECK_LOG, $env:JADE_DIST_CHECK_DATA, $env:JADE_DIST_CHECK_STAY
    try {
        $env:JADE_DIST_CHECK_LOG = $roleLog
        $env:JADE_DIST_CHECK_DATA = Join-Path $tmp 'electron-role-data'
        $env:JADE_DIST_CHECK_STAY = '120'
        Remove-Item $roleLog -ErrorAction SilentlyContinue
        $running = Start-OnDesktop $desk "`"$exe`""
    } finally { $env:JADE_DIST_CHECK_LOG, $env:JADE_DIST_CHECK_DATA, $env:JADE_DIST_CHECK_STAY = $saved }
    Confirm-That ([bool](Wait-For { Test-Path $roleLog } 30)) 'Electron 版の役が動いている'
    Invoke-TakeoverFromElectron
    Confirm-That (-not (Get-Process -Id $running -ErrorAction SilentlyContinue)) 'インストーラーが、動いていた Electron 版を止めた'
    $id = Start-Gpui
    Stop-Gpui $id

    Write-Output '6. 壊れた場合（動いている GPUI 版が使えなくならないこと）'
    $installed = Get-InstalledFiles
    foreach ($case in @(
            @{ name = 'Jade-latest.json が壊れている'; latest = '{壊れた' },
            @{ name = 'ファイル名が形に合わない'; latest = '{"version":"9.9.9","file":"evil.exe"}' },
            @{ name = '共有フォルダに届かない'; dir = (Join-Path $tmp 'no-such-share') })) {
        if ($case.latest) { [IO.File]::WriteAllText((Join-Path $share $LatestName), $case.latest, $Utf8NoBom); Set-UpdateDir $share }
        if ($case.dir) { Set-UpdateDir $case.dir }
        $id = Start-Gpui
        Start-Sleep -Seconds 3
        Confirm-That (-not (Test-UpdateNotice)) "$($case.name): 起動のときは何も知らせない"
        Stop-Gpui $id
        Start-Sleep -Seconds 3
        Confirm-That ((Get-InstalledVersion) -eq $g0 -and ((Get-InstalledFiles) -join '|') -eq ($installed -join '|')) "$($case.name): 入れ替えずに $g0 のまま"
        if ($case.latest) {
            $e = Invoke-ElectronUpdate $eOld
            Confirm-That (-not $e.ok) "$($case.name): Electron 版の更新の判断も入れ替えない（$($e.error)）"
        }
    }
    Set-UpdateDir $share

    Write-Output '6b. インストーラーが途中で止まった（使用中のファイルで古い版を消せない）'
    Copy-Item (Join-Path $build (Get-InstallerName $g1 $TestProduct)) $share -Force
    # 共有フォルダは $g0 を指したままにする（この後に起こす GPUI 版が、終わるときに入れ替えないように）
    Write-Latest $share $g0 '' $TestProduct
    $locked = [IO.File]::Open($exe, 'Open', 'Read', 'Read')
    try {
        # 古い版のアンインストーラーが使用中のファイルを動かせずに戻し、インストーラーは 5 回やり直してから、確認の窓を出して止まる
        $code = Invoke-Installer (Join-Path $build (Get-InstallerName $g1 $TestProduct)) '/S --updated' 60
    } finally { $locked.Close() }
    Confirm-That ($code -ne 0) "インストーラーが入れ替えられずに止まった（終了コード $code。-1 は確認の窓で止まったので止めた）"
    Confirm-That ((Get-InstalledVersion) -eq $g0 -and ((Get-InstalledFiles) -join '|') -eq ($installed -join '|')) "止まった後も $g0 のまま（ファイルも登録も戻っている）"
    $id = Start-Gpui
    Stop-Gpui $id

    Write-Output '5b. アンインストール（GPUI 版のアンインストーラー）。データは残る。動いている GPUI 版を止める'
    # Electron 版に戻すとき、Electron 版のインストーラーは GPUI 版のアンインストーラーをこの形（/S）で呼ぶ。
    # Electron 版のインストーラー自身は、1 つのプロセスで動く GPUI 版を見落とす（tools/dist/installer.nsh）ので、ここで止まることが要る
    $id = Start-Gpui
    Remove-TestInstall $installDir
    Confirm-That (-not (Get-Process -Id $id -ErrorAction SilentlyContinue)) 'アンインストーラーが、動いていた GPUI 版を止めた'
    Confirm-That (-not (Get-TestLeftovers $installDir)) "登録・ショートカット・インストール先が消えた: $(Get-TestLeftovers $installDir)"
    Confirm-That ((Get-ElectronDataPrint) -eq $electronData -and (Test-Path (Join-Path $appData 'jade-gpui\ui-state.json'))) 'データ（%APPDATA%\Jade・%APPDATA%\jade-gpui）は残っている'
} catch {
    $failures.Add("途中で止まった: $($_.Exception.Message)")
    Write-Output "  NG: 途中で止まった: $($_.Exception.Message)"
    Write-Output $_.ScriptStackTrace
} finally {
    Copy-Item (Join-Path $share $LatestName) $evidence -ErrorAction SilentlyContinue
    Copy-Item (Get-StateFile) $evidence -ErrorAction SilentlyContinue
    Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($tmp, [StringComparison]::OrdinalIgnoreCase) } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    Remove-TestInstall $installDir
    Close-HiddenDesktop $desk
    if (-not $Keep) { Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue }
}

Write-Output ''
Write-Output '後片付け'
$left = Get-TestLeftovers $installDir
Confirm-That (-not $left) "試験用の物が残っていない: $($left -join ', ')"
Confirm-That (((git -C $jade status --short) -join "`n") -eq ($jadeStatus -join "`n")) 'Electron 版のリポジトリを書き換えていない'
if ($failures.Count) { throw "確かめられなかった項目が $($failures.Count) 件あります:`n$($failures -join "`n")" }
Write-Output 'すべて通った'
