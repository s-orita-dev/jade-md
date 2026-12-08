# 配布の道具（tools\dist）の決まりを、一時フォルダだけで確かめる（関門 ① が回す。cargo もインストーラーも動かさない）。
#   - 版の情報 Jade-latest.json の形が Electron 版（build/release.js・withdraw.js）と同じ
#   - 最初の「Jade」としてのリリースは、版の指定が無いと止まる
#   - 取り下げは、前の版のインストーラーに向け直し、いちばん新しい版を withdrawn に残す（前の版が Electron 版 1.x でも）
#   - 試験用の別名の登録のキー（GUID）が、electron-builder の作り方と同じ
$ErrorActionPreference = 'Stop'
$dist = Join-Path $PSScriptRoot 'dist'
. (Join-Path $dist 'common.ps1')
. (Join-Path $dist 'jadetest.ps1')

$failures = 0
function Check([bool]$Ok, [string]$What) {
    if ($Ok) { Write-Output "ok: $What" } else { Write-Output "NG: $What"; $script:failures++ }
}

# 道具を別の PowerShell で動かし、出力（エラーも）と終了コードを返す
function Invoke-Tool([string]$Name, [string[]]$ToolArgs) {
    $ErrorActionPreference = 'Continue'
    $out = & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $dist $Name) @ToolArgs 2>&1 | ForEach-Object { "$_" }
    [pscustomobject]@{ Code = $LASTEXITCODE; Text = ($out -join "`n") }
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) "jade-test-dist-$PID"
New-Item -ItemType Directory -Force $tmp | Out-Null
try {
    # electron-builder（app-builder-lib の NsisTarget.js）が com.jcs.knowledgememo から作る GUID。Electron 版の登録のキーの名前
    Check ((Get-AppGuid 'com.jcs.knowledgememo') -eq 'ef0271a9-89c1-58e5-aa6b-2c5aef586551') 'appId から作る GUID が electron-builder と同じ'
    Check ((Get-InstallerName '2.0.0') -eq 'Jade-Setup-2.0.0.exe' -and (Get-ZipName '2.0.0') -eq 'Jade-2.0.0-win.zip') '配る物の名前が Electron 版と同じ形'
    Check ((Get-InstallerName '2.0.0' $TestProduct) -eq 'JadeTest-Setup-2.0.0.exe') '試験用の別名の名前'

    # 版の情報の形（Electron 版の release.js: { version, file, date }。withdraw.js は withdrawn を足す）
    Write-Latest $tmp '2.0.1'
    $raw = [IO.File]::ReadAllText((Join-Path $tmp $LatestName))
    $info = $raw | ConvertFrom-Json
    Check (($info.PSObject.Properties.Name -join ',') -eq 'version,file,date') "Jade-latest.json の項目が version・file・date（$($info.PSObject.Properties.Name -join ',')）"
    Check ($info.file -eq 'Jade-Setup-2.0.1.exe' -and $info.date -match '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$') 'file がインストーラーで、date が ISO の形'
    Check ($raw[0] -ne [char]0xFEFF) 'BOM を付けない'
    # Electron 版 main/updates.js のインストーラーの名前の形
    Check ($info.file -match '^[\w.-]+-Setup-\d+\.\d+\.\d+\.exe$') 'Electron 版の更新が受け付ける名前の形'

    # 取り下げ: 2.0.1 → 2.0.0（GPUI 版）→ 1.1.0（Electron 版）。withdrawn はいちばん新しい 2.0.1 のまま
    foreach ($v in '2.0.0', '1.1.0') { [IO.File]::WriteAllText((Join-Path $tmp (Get-InstallerName $v)), 'x') }
    $r = Invoke-Tool 'withdraw.ps1' @('2.0.0', '-Dir', $tmp)
    $info = Read-Latest $tmp
    Check ($r.Code -eq 0 -and $info.version -eq '2.0.0' -and $info.file -eq 'Jade-Setup-2.0.0.exe' -and $info.withdrawn -eq '2.0.1') "取り下げで前の版に向け直す（$($r.Text)）"
    $r = Invoke-Tool 'withdraw.ps1' @('1.1.0', '-Dir', $tmp)
    $info = Read-Latest $tmp
    Check ($r.Code -eq 0 -and $info.version -eq '1.1.0' -and $info.withdrawn -eq '2.0.1') 'Electron 版の版にも向け直せ、withdrawn はいちばん新しい版のまま'
    $r = Invoke-Tool 'withdraw.ps1' @('0.9.0', '-Dir', $tmp)
    Check ($r.Code -ne 0 -and (Read-Latest $tmp).version -eq '1.1.0') 'インストーラーの無い版には向け直さず、何も書き換えない'
    $r = Invoke-Tool 'withdraw.ps1' @('2.0.0', '-Dir', $tmp)
    Check ($r.Code -ne 0) '今の版より新しい版には、取り下げで向け直さない'

    # 最初の「Jade」としてのリリース（Cargo.toml の版が 0.x）は、patch などでは止まる。テストより前に止まる
    if ((Get-CargoVersion).StartsWith('0.')) {
        $r = Invoke-Tool 'release.ps1' @('patch', '-Dir', $tmp)
        Check ($r.Code -ne 0 -and $r.Text -match '最初の「Jade」としてのリリース') '最初のリリースは版の指定が無いと止まる'
    }
    # 試すための「更新の確認先」（dist.ps1 -PlaceIn）に、共有フォルダ（release.ps1 の置き場所）は使えない。ビルドより先に止まる
    $env:JADE_RELEASE_DIR = $tmp
    try {
        $r = Invoke-Tool 'dist.ps1' @('-Version', '2.0.0', '-PlaceIn', "$tmp\")
    } finally { Remove-Item Env:JADE_RELEASE_DIR }
    Check ($r.Code -ne 0 -and $r.Text -match '共有フォルダに置くのは release.ps1') "dist.ps1 -PlaceIn は共有フォルダを受け付けない（$($r.Text.Split("`n")[0])）"
    Check ($r.Text -notmatch 'Compiling|ビルド') 'ビルドより先に止まる'

    # 置き場所の版（取り下げた版も）より新しくなければ止まる
    #   取り下げた版は、今の版（Cargo.toml）より必ず新しい番号にする。今の版より古い番号を渡すと、release.ps1 は
    #   「今の版より古い」で先に止まり、ここで見たい置き場所との比べまで届かない（今の版が 2.0.1 を越えて、この確かめが落ちていた）
    Write-Latest $tmp '1.1.0' '99.0.1'
    $r = Invoke-Tool 'release.ps1' @('99.0.1', '-Dir', $tmp)
    Check ($r.Code -ne 0 -and $r.Text -match '新しくありません') "取り下げた版（99.0.1）より新しくない版では止まる（$($r.Text.Split("`n")[0])）"
} finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failures) { Write-Output "$failures 件が通らなかった"; exit 1 }
Write-Output 'すべて通った'
