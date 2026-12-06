# 配った版を取り下げる（Electron 版の npm run withdraw と同じ形で Jade-latest.json を書く）。
#   Jade-latest.json を、置き場所に残っている前の版のインストーラーに向け直し、取り下げた版を withdrawn に書く。
#   まだ入れ替えていない人に、取り下げた版を知らせなくなる。取り下げた版のインストーラーは調べるために残す。
#   前の版は Electron 版（1.x）でもよい（Electron 版と GPUI 版は、同じ Jade-latest.json と同じ名前のインストーラーで配る）
#
#   .\tools\dist\withdraw.ps1 2.0.0               # 2.0.0 に向け直す
#   .\tools\dist\withdraw.ps1 2.0.0 -Dir \\fileserver\share\test
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$To,
    [string]$Dir = ''
)
. (Join-Path $PSScriptRoot 'common.ps1')

$Dir = Resolve-ShareDir $Dir
if (-not (Test-VersionText $To)) { throw "版の指定が正しくありません: $To（1.2.3 の形）" }
$latest = Read-Latest $Dir
if (-not $latest) { throw "$(Join-Path $Dir $LatestName) がありません（何も配っていません）" }
if (-not (Test-Newer $latest.version $To)) { throw "戻す先（$To）が、いま配っている版（$($latest.version)）より古くありません。新しい版は release.ps1 で配ります" }
$setup = Join-Path $Dir (Get-InstallerName $To)
if (-not (Test-Path $setup)) { throw "戻す先のインストーラーがありません: $setup（消してしまった版には戻せません）" }

# withdrawn には、これまでに配った中でいちばん新しい版を残す（続けて 2 回取り下げても、最初に取り下げた新しい版を忘れない。
# 次のリリースの番号は、これより新しくなければならない。Electron 版の build/withdraw.js と同じ）
$withdrawn = if ($latest.withdrawn -and (Test-Newer $latest.withdrawn $latest.version)) { $latest.withdrawn } else { $latest.version }
Write-Latest $Dir $To $withdrawn
Write-Output "$LatestName を $($latest.version) から $To に向け直しました"
