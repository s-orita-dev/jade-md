# 押す位置が Jade の窓の四角の中かを、押す前に確かめる（drive.ps1 の位置で押す手が使う。テストは tools\test-drive-bounds.ps1）。
#   2026-12-02、前の撮りの寸法で書いた mdown を、ユーザーが窓を縮めた後に送り、窓の外（右へ 420px）で押した。
#   外なら、押さずに止まる（窓の外は、ユーザーのほかのアプリかもしれない）

# $rect: 窓の四角（GetWindowRect。Left・Top・Right・Bottom）。$x・$y: 窓の左上からの位置
function Assert-InWindow($rect, [int]$x, [int]$y) {
    $w = $rect.Right - $rect.Left
    $h = $rect.Bottom - $rect.Top
    if ($x -lt 0 -or $y -lt 0 -or $x -ge $w -or $y -ge $h) {
        throw "押す位置 ($x, $y) が Jade の窓の外です（窓は $w×$h）。押しません（窓の大きさが変わっていないか、shot か doctor で見直す）"
    }
}
