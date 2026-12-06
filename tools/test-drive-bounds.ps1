# drive.ps1 の位置で押す手（click・rclick・drag・move・mdown・cclick・crclick・cdclick・wheel）が、Jade の窓の四角の外の位置では
#   押さずに止まることを確かめる（画面は操作しない）。
#   powershell -NoProfile -File tools\test-drive-bounds.ps1    … 通れば終了コード 0、落ちれば 1
# 2026-12-02、前の撮りの寸法で書いた mdown を、ユーザーが窓を縮めた後に送り、窓の外（右へ 420px）で押した。
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$scripts = Join-Path $repo '.claude\skills\verify\scripts'
$guard = Join-Path $scripts 'point-guard.ps1'

$failed = 0
function Test-Case($name, [scriptblock]$check) {
    try {
        & $check
        Write-Output "OK  $name"
    } catch {
        Write-Output "NG  $name : $($_.Exception.Message)"
        $script:failed++
    }
}

Test-Case 'point-guard.ps1 がある' {
    if (-not (Test-Path $guard)) { throw "$guard が無い" }
}
if (Test-Path $guard) { . $guard }

# 窓の四角（画面の位置。左上 100,200・幅 800・高さ 600）
$rect = [pscustomobject]@{ Left = 100; Top = 200; Right = 900; Bottom = 800 }

Test-Case '窓の中の位置（左上・真ん中・右下の 1 つ手前）では止まらない' {
    foreach ($p in @(@(0, 0), @(400, 300), @(799, 599))) { Assert-InWindow $rect $p[0] $p[1] }
}

Test-Case '窓の外の位置（右・下・左・上）では、押さずに止まる' {
    foreach ($p in @(@(800, 10), @(10, 600), @(-1, 10), @(10, -1), @(1220, 450))) {
        $threw = $false
        try { Assert-InWindow $rect $p[0] $p[1] } catch { $threw = $_.Exception.Message -match '窓の外' }
        if (-not $threw) { throw "($($p[0]), $($p[1])) で止まらなかった" }
    }
}

# drive.ps1 の位置で押す所が、押す前に Assert-InWindow で確かめていること
Test-Case 'drive.ps1 の位置で押す手が、押す前に Assert-InWindow を呼ぶ' {
    $text = [IO.File]::ReadAllText((Join-Path $scripts 'drive.ps1'))
    if ($text -notmatch "\. \(Join-Path \`$PSScriptRoot 'point-guard\.ps1'\)") { throw 'point-guard.ps1 を読み込んでいない' }
    foreach ($name in 'Send-Click', 'Send-Wheel', 'Send-Drag') {
        if ($text -notmatch "(?s)function $name\b[^{]*\{(?:(?!\nfunction ).)*?Assert-InWindow(?:(?!\nfunction ).)*?SetCursorPos") { throw "$name が SetCursorPos の前に Assert-InWindow を呼ばない" }
    }
    foreach ($verb in 'move', 'mdown', 'cdclick') {
        if ($text -notmatch "(?s)'$verb' \{(?:(?!\n                '[a-z]+' \{).)*?Assert-InWindow") { throw "run の $verb が Assert-InWindow を呼ばない" }
    }
}

if ($failed -gt 0) {
    Write-Output "落ちた: $failed 件"
    exit 1
}
Write-Output '全部通りました'
