# 荒いデータ（長い名前・多い件数・深い階層）で、Electron 版と jade-gpui を並べて撮る。欄からのはみ出しや重なりを見つけるためのもの。
#
#   powershell -NoProfile -File tools\visual\stress.ps1                       … 3 組（dark・窓枠、light・ブロック、帳面）を撮る
#   powershell -NoProfile -File tools\visual\stress.ps1 -Width 760 -Height 700 … 狭い窓で撮る
#
# 見本の Vault は stress-vault.mjs が一時フォルダに作る（毎回同じ中身）。場面は stress-scenes.json。撮り方と出力は run.ps1 と同じ。
# ふつうの撮り比べ（run.ps1）は、短くて行儀のよい見本しか使わない。長い語を入れた検索欄の突き抜けや、
# 見出しの多いメモでの節の重なりは、そちらでは見つからなかった（2026-11-28）。
param(
    [string[]]$Configs = @('dark:frame', 'light:block', 'ledger:frame'),
    [int]$Width = 1280,
    [int]$Height = 800,
    [string]$Out = ''
)
$ErrorActionPreference = 'Stop'
$src = Join-Path $env:TEMP "jade-visual-stress-src-$PID"
& node (Join-Path $PSScriptRoot 'stress-vault.mjs') $src
if ($LASTEXITCODE -ne 0) { throw '荒いデータの Vault を作れませんでした' }
try {
    $a = @{ Configs = $Configs; Width = $Width; Height = $Height; Scenes = 'stress-scenes.json'; SampleVault = $src }
    if ($Out) { $a.Out = $Out }
    & (Join-Path $PSScriptRoot 'run.ps1') @a
} finally {
    Remove-Item $src -Recurse -Force -ErrorAction SilentlyContinue
}
