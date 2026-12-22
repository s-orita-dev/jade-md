# 試験用の別名（JadeTest）で入れたものを調べる・片付ける道具（dot-source して使う。check.ps1 が使う）。
#   本物の Jade（製品名 Jade、appId com.jcs.knowledgememo）の登録・インストール先・ショートカットには触れない。
#   ここで扱うキーと場所は、すべて試験用の appId（<本物>.test）と製品名 JadeTest から決まるものだけ

. (Join-Path $PSScriptRoot 'common.ps1')

# electron-builder が appId から作る GUID（UUID v5。名前空間は electron-builder の決まりの 50e065bc-3134-11e6-9bab-38c9862bdaf3）。
# app-builder-lib の NsisTarget.js と同じ作り方。インストールの登録のキーの名前になる
function Get-AppGuid([string]$AppId) {
    $ns = [Guid]'50e065bc-3134-11e6-9bab-38c9862bdaf3'
    $nsBytes = $ns.ToByteArray()
    # .NET の Guid は先頭の 3 つの欄を逆の順で持つので、RFC 4122 の順に直してから使う
    [Array]::Reverse($nsBytes, 0, 4); [Array]::Reverse($nsBytes, 4, 2); [Array]::Reverse($nsBytes, 6, 2)
    $sha1 = [Security.Cryptography.SHA1]::Create()
    $hash = $sha1.ComputeHash([byte[]]($nsBytes + [Text.Encoding]::UTF8.GetBytes($AppId)))
    $b = $hash[0..15]
    $b[6] = ($b[6] -band 0x0f) -bor 0x50
    $b[8] = ($b[8] -band 0x3f) -bor 0x80
    $hex = ($b | ForEach-Object { $_.ToString('x2') }) -join ''
    '{0}-{1}-{2}-{3}-{4}' -f $hex.Substring(0, 8), $hex.Substring(8, 4), $hex.Substring(12, 4), $hex.Substring(16, 4), $hex.Substring(20, 12)
}

# 試験用の物の場所（製品名 JadeTest・試験用の appId から決まる）
function Get-TestPlaces {
    $jade = Resolve-JadeRepo
    $appId = (Get-Content (Join-Path $jade 'package.json') -Raw -Encoding UTF8 | ConvertFrom-Json).build.appId + '.test'
    $guid = Get-AppGuid $appId
    [pscustomobject]@{
        AppId        = $appId
        Guid         = $guid
        InstallKey   = "HKCU:\Software\$guid"
        UninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$guid"
        StartMenu    = Join-Path ([Environment]::GetFolderPath('Programs')) "$TestProduct.lnk"
        Desktop      = Join-Path ([Environment]::GetFolderPath('Desktop')) "$TestProduct.lnk"
        # インストーラーが自分の写しを置く場所（installer.nsh の APP_INSTALLER_STORE_FILE。<小文字の名前>-updater\installer.exe）
        UpdaterCache = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) "$($TestProduct.ToLowerInvariant())-updater"
    }
}

# 試験用の物が 1 つでも残っていれば、その一覧を返す（空なら残っていない）
function Get-TestLeftovers([string]$InstallDir) {
    $t = Get-TestPlaces
    $left = @()
    foreach ($k in $t.InstallKey, $t.UninstallKey) { if (Test-Path $k) { $left += $k } }
    foreach ($f in $t.StartMenu, $t.Desktop, $t.UpdaterCache) { if (Test-Path $f) { $left += $f } }
    if ($InstallDir -and (Test-Path $InstallDir)) { $left += $InstallDir }
    $left
}

# 試験用に入れたものを消す: 登録があればアンインストーラーを静かに動かし、それでも残ったものを消す
function Remove-TestInstall([string]$InstallDir) {
    $t = Get-TestPlaces
    $u = Get-ItemProperty $t.UninstallKey -ErrorAction SilentlyContinue
    if ($u -and $u.QuietUninstallString -match '^"([^"]+)"') {
        $uninstaller = $Matches[1]
        if (Test-Path $uninstaller) {
            # アンインストーラーは自分を一時フォルダへ写して起こし直すので、終わりは登録が消えるのを見て待つ
            Start-Process $uninstaller -ArgumentList '/currentuser', '/S' | Out-Null
            for ($i = 0; $i -lt 60 -and (Test-Path $t.UninstallKey); $i++) { Start-Sleep -Milliseconds 500 }
        }
    }
    foreach ($k in $t.InstallKey, $t.UninstallKey) { Remove-Item $k -Recurse -Force -ErrorAction SilentlyContinue }
    foreach ($f in $t.StartMenu, $t.Desktop, $t.UpdaterCache) { Remove-Item $f -Recurse -Force -ErrorAction SilentlyContinue }
    if ($InstallDir) { Remove-Item $InstallDir -Recurse -Force -ErrorAction SilentlyContinue }
}

# ショートカットの先と AppUserModelID を読む（{ Target; Arguments; Aumid }）
function Read-Shortcut([string]$Path) {
    $sh = New-Object -ComObject WScript.Shell
    $lnk = $sh.CreateShortcut($Path)
    $folder = (New-Object -ComObject Shell.Application).Namespace((Split-Path $Path -Parent))
    $item = $folder.ParseName((Split-Path $Path -Leaf))
    [pscustomobject]@{
        Target    = $lnk.TargetPath
        Arguments = $lnk.Arguments
        Description = $lnk.Description
        Aumid     = $item.ExtendedProperty('System.AppUserModel.ID')
    }
}
