# 2 つのフォルダの同じ名前の PNG を並べ、違いの画像と、違う画素の割合の表を作る。
#   Electron 版と jade-gpui を比べる（run.ps1 が呼ぶ）ほか、同じアプリの 1 回目と 2 回目を比べて、撮り直しで同じ状態が撮れたかを見る。
#
#   powershell -NoProfile -File tools\visual\compose.ps1 -Left <A のフォルダ> -Right <B のフォルダ> -Out <出力>
#
# 出力: <Out>\side\<名前>.png（左 A・右 B）、<Out>\diff\<名前>.png（違う画素を赤、同じ画素を薄い灰色）、<Out>\summary.tsv
# 片方にしか無い画像は「片方だけ」として表に書く（一致とは数えない）。大きさが違うときは、重なる範囲だけを比べ、表に両方の大きさを書く。
param(
    [Parameter(Mandatory = $true)][string]$Left,
    [Parameter(Mandatory = $true)][string]$Right,
    [Parameter(Mandatory = $true)][string]$Out,
    [string]$LeftLabel = 'Electron',
    [string]$RightLabel = 'jade-gpui',
    # 画素が「違う」とみなす RGB の差の合計（Electron 版の test/visual と同じ）
    [int]$Tolerance = 40
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class VisualDiff {
    static byte[] Pixels(Bitmap b, out int stride) {
        var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        stride = d.Stride;
        var buf = new byte[d.Stride * b.Height];
        Marshal.Copy(d.Scan0, buf, 0, buf.Length);
        b.UnlockBits(d);
        return buf;
    }
    // 違いの画像を作り、違う画素の数を返す（重なる範囲だけ）
    public static long Diff(Bitmap a, Bitmap b, int tol, string outPath) {
        int w = Math.Min(a.Width, b.Width), h = Math.Min(a.Height, b.Height);
        int sa, sb;
        var pa = Pixels(a, out sa); var pb = Pixels(b, out sb);
        var o = new Bitmap(w, h, PixelFormat.Format32bppArgb);
        var od = o.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.WriteOnly, PixelFormat.Format32bppArgb);
        var po = new byte[od.Stride * h];
        long n = 0;
        for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) {
            int ia = y * sa + x * 4, ib = y * sb + x * 4, io = y * od.Stride + x * 4;
            int d = Math.Abs(pa[ia] - pb[ib]) + Math.Abs(pa[ia + 1] - pb[ib + 1]) + Math.Abs(pa[ia + 2] - pb[ib + 2]);
            if (d > tol) { n++; po[io] = 0; po[io + 1] = 0; po[io + 2] = 255; po[io + 3] = 255; }
            else { byte v = (byte)(235 - (pa[ia] + pa[ia + 1] + pa[ia + 2]) / 3 / 6); po[io] = v; po[io + 1] = v; po[io + 2] = v; po[io + 3] = 255; }
        }
        Marshal.Copy(po, 0, od.Scan0, po.Length);
        o.UnlockBits(od);
        o.Save(outPath, ImageFormat.Png);
        o.Dispose();
        return n;
    }
    // 左右に並べ、上に見出しの帯を付ける
    public static void Side(Bitmap a, Bitmap b, string la, string lb, string outPath) {
        const int band = 36, gap = 12;
        int w = a.Width + gap + b.Width, h = band + Math.Max(a.Height, b.Height);
        using (var o = new Bitmap(w, h))
        using (var g = Graphics.FromImage(o))
        using (var f = new Font("Segoe UI", 14, FontStyle.Bold, GraphicsUnit.Pixel)) {
            g.Clear(Color.FromArgb(255, 60, 60, 60));
            g.DrawString(la, f, Brushes.White, 8, 8);
            g.DrawString(lb, f, Brushes.White, a.Width + gap + 8, 8);
            g.DrawImage(a, 0, band, a.Width, a.Height);
            g.DrawImage(b, a.Width + gap, band, b.Width, b.Height);
            o.Save(outPath, ImageFormat.Png);
        }
    }
}
'@

$sideDir = Join-Path $Out 'side'
$diffDir = Join-Path $Out 'diff'
New-Item -ItemType Directory -Force $sideDir, $diffDir | Out-Null
$names = @(Get-ChildItem $Left, $Right -Filter *.png | ForEach-Object Name | Sort-Object -Unique)
$rows = @("name`tresult`tdiff_ratio`tleft_size`tright_size")
foreach ($n in $names) {
    $pa = Join-Path $Left $n; $pb = Join-Path $Right $n
    if (-not (Test-Path $pa) -or -not (Test-Path $pb)) {
        $rows += "$n`t片方だけ`t`t$(if (Test-Path $pa) { 'あり' } else { 'なし' })`t$(if (Test-Path $pb) { 'あり' } else { 'なし' })"
        continue
    }
    $a = [Drawing.Bitmap]::FromFile((Resolve-Path $pa).Path)
    $b = [Drawing.Bitmap]::FromFile((Resolve-Path $pb).Path)
    try {
        [VisualDiff]::Side($a, $b, $LeftLabel, $RightLabel, (Join-Path $sideDir $n))
        $count = [VisualDiff]::Diff($a, $b, $Tolerance, (Join-Path $diffDir $n))
        $area = [Math]::Min($a.Width, $b.Width) * [Math]::Min($a.Height, $b.Height)
        $sameSize = $a.Width -eq $b.Width -and $a.Height -eq $b.Height
        $result = if (-not $sameSize) { '大きさが違う' } elseif ($count -eq 0) { '同じ' } else { '違う' }
        $rows += "$n`t$result`t$([Math]::Round($count / $area, 4))`t$($a.Width)x$($a.Height)`t$($b.Width)x$($b.Height)"
    } finally { $a.Dispose(); $b.Dispose() }
}
[IO.File]::WriteAllLines((Join-Path $Out 'summary.tsv'), [string[]]$rows, (New-Object Text.UTF8Encoding $false))
$rows | ForEach-Object { Write-Output $_ }
