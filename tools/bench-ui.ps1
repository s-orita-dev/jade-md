# 起動の後の操作の速さとメモリを、2 つ以上の exe で交互に測る（docs/PERF.md の「起動の後の操作とメモリ」）。
#
#   powershell -NoProfile -File tools\bench-ui.ps1 -Scene keys     -Exe a.exe,b.exe,electron   … 打鍵から描画まで
#   powershell -NoProfile -File tools\bench-ui.ps1 -Scene window   -Exe a.exe,electron   … 起動から見える窓が出るまで（R25）
#   powershell -NoProfile -File tools\bench-ui.ps1 -Scene diagrams -Exe a.exe         … 図 50 個のメモを開く・スクロールする
#   powershell -NoProfile -File tools\bench-ui.ps1 -Scene tray     -Exe a.exe,b.exe   … トレイに常駐している間のメモリ
#   powershell -NoProfile -File tools\bench-ui.ps1 -Report .audit\bench\<時刻>-<場面>  … 残した結果の集計だけを出す
#
# 測り方（bench-startup.ps1 と同じく、アプリの中には手を入れず、外から画面を見て測る）
#   - 回ごとに、Vault の写しと空の APPDATA を作って起動する。exe は 1 回ずつ交互に（A, B, A, B, …）起動する。
#   - keys: メモを Ctrl+P で開き、4 行目の行頭で 1 文字ずつ SendInput で打つ。打った時刻から、その行の帯
#     （最初の 1 文字で変わった行）の画素が変わるまでを 1 打の時間とする。帯だけを撮るので、撮る間隔は 1 ms ほど。
#     行頭に打つので、行の残りがずれて数百画素以上変わる。カーソルは点滅しない（jade-gpui に点滅が無い）。
#     小さいメモ（約 40 行）と大きいメモ（約 68 万字。S3 で数えた Vault で一番大きいメモより少し大きい）の両方で打つ。
#   - diagrams: 図の無いメモ（図の所を ```text のコードにしたもの）と、図 50 個のメモを、この順に開く。
#     Enter から本文の欄が最初に変わるまでと、変化が 3 秒止まるまで（見えている図が描き終わるまで）を測る。
#     その後、本文の上でホイールを 1 目盛りずつ 50 ms おきに回し、回してから本文の中ほどの横の帯が変わるまでを 1 目盛りの時間とする。
#     50 ms を超えた目盛りを「引っかかり」と数える。帯が空いた所で変わらなかった目盛りは miss に数え、欄全体も変わらなくなったら文末と見なして止める。
#   - window: 起動の直前から、見える本体の窓が出るまで（R25）。2 回目以降の起動を測るので、exe ごとに同じ写しを使い、空回しを 1 回する。
#     jade-gpui は JADE_STARTUP_TRACE に起動の区切り（main・GPUI の用意・JadeApp::new・最初の描画など）を書くので、t_<区切り> の列に並べる。
#   - tray: 一覧が出てから 3 秒後（表示中）、ウィンドウに WM_CLOSE（× と同じ道）を送って隠し、3・10・30 秒後の
#     作業セットと専用のメモリ（Private Bytes）を測る。WebView2 などの子孫のプロセスも足す。
#   - ほかの窓が前に出た・上に重なった回は捨てて測り直す（-MaxDiscard 回まで。tray はメモリだけを見るので捨てない）。画面の鍵は bench-startup.ps1・drive.ps1 と同じ。
# 結果は <リポジトリ>\.audit\bench\<時刻>-<場面>\（git の外）に、results.tsv（回ごと）・samples.tsv（1 打・1 目盛りごと）と画像を残す。
param(
    [ValidateSet('', 'keys', 'diagrams', 'tray', 'window')]
    [string]$Scene = '',
    [string[]]$Exe = @(),
    [string]$Report = '',
    [int]$Runs = 5,
    [int]$Keys = 40,
    [int]$Notches = 600,
    # 画面の鍵を待つ長さ（分）。並んで動く会話が画面を長く使うことがある
    [int]$LockWaitMin = 120,
    # 続けて邪魔されたときに測り直す回数の上限
    [int]$MaxDiscard = 6,
    # tray で開く Vault（既定は見た目の道具のテスト用 Vault）。keys・diagrams はメモを作って開く
    [string]$Vault = '',
    # -Exe に electron と書いたときに動かす Electron 版（keys と window で使う。bench-startup.ps1 と同じ既定）
    [string]$ElectronDir = 'C:\projects\Jade\dist\win-unpacked',
    # jade-gpui の ui-state.json（テーマ・形など。drive.ps1 の -UiState と同じ）。無ければ初めての起動の既定
    [string]$UiState = ''
)
$ErrorActionPreference = 'Stop'

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not $Vault) { $Vault = Join-Path $repo 'tools\visual\vault' }
$work = Join-Path $env:TEMP 'jade-bench-ui'
$lockFile = Join-Path $env:TEMP 'jade-verify-screen.lock'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$out = Join-Path $repo ".audit\bench\$stamp-$Scene"
# 本文の欄（ウィンドウの幅・高さに対する割合 x0,y0,x1,y1）。一覧と、下の文字数の帯を含めない
$bodyArea = [double[]](0.30, 0.12, 0.97, 0.88)
# スクロールで見る帯（本文の中ほどの横に細い帯。撮る時間を短くして、時刻を細かくする）
$scrollArea = [double[]](0.30, 0.47, 0.75, 0.52)

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -ReferencedAssemblies System.Drawing, System.Windows.Forms @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class JadeUi {
    // ユーザーの入力を見分ける（drive.ps1 の Wait-UserIdle と同じ考え）。この道具が入力を送ったら MarkOwn で最後の入力の時刻を覚え、
    // 測っている間に最後の入力の時刻がそれと違えば、ユーザーが打った・動かした（その回は捨てる）
    [StructLayout(LayoutKind.Sequential)] public struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LASTINPUTINFO i);
    public static uint LastInputTick() { var i = new LASTINPUTINFO(); i.cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO)); GetLastInputInfo(ref i); return i.dwTime; }
    public static uint IdleMs() { return (uint)Environment.TickCount - LastInputTick(); }
    public static uint OwnTick;
    public static bool UserInput;
    // 送った入力が最後の入力の時刻に入るのは、SendInput から戻った少し後のことがある。送った時刻から 150 ms までの入力は、自分の分とみなす
    public static void MarkOwn() { OwnTick = (uint)Environment.TickCount; }
    public static bool IsUser() { return (int)(LastInputTick() - OwnTick) > 150; }
    public static void CheckUser() { if (IsUser()) UserInput = true; }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    // INPUT の共用体は MOUSEINPUT が一番大きいので、その大きさに合わせる（drive.ps1 と同じ）
    [StructLayout(LayoutKind.Explicit, Size = 40)] struct INPUT {
        [FieldOffset(0)] public uint type;
        [FieldOffset(8)] public KEYBDINPUT ki;
        [FieldOffset(8)] public int mx; [FieldOffset(12)] public int my; [FieldOffset(16)] public int mdata; [FieldOffset(20)] public uint mflags;
    }

    public static void Front(IntPtr h) {
        // 別のアプリが前にあると SetForegroundWindow が効かないので、Alt を押して離してから呼ぶ（drive.ps1 と同じ）
        keybd_event(0x12, 0, 0, UIntPtr.Zero);
        keybd_event(0x12, 0, 2, UIntPtr.Zero);
        MarkOwn();
        ShowWindow(h, 9);
        SetForegroundWindow(h);
    }

    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);

    // pid の見えている本体の窓が出るまで待ち、sw の時刻（ms）を返す。1 ms ごとに見る（窓が出た時刻を細かく取るため）
    public static double WaitVisible(int pid, Stopwatch sw, int timeoutMs) {
        while (sw.ElapsedMilliseconds < timeoutMs) {
            bool found = false;
            EnumWindows((h, l) => {
                uint p; GetWindowThreadProcessId(h, out p);
                if (p == pid && IsWindowVisible(h) && (GetWindowLong(h, -20) & 0x80) == 0) { found = true; return false; }
                return true;
            }, IntPtr.Zero);
            if (found) return sw.Elapsed.TotalMilliseconds;
            System.Threading.Thread.Sleep(1);
        }
        return -1;
    }

    // 本体の窓（隠れていても返す）。書き留め窓（WS_EX_TOOLWINDOW）は除く（drive.ps1 と同じ）
    public static IntPtr MainOf(int pid) {
        IntPtr h = IntPtr.Zero;
        while ((h = FindWindowEx(IntPtr.Zero, h, "Zed::Window", null)) != IntPtr.Zero) {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid && (GetWindowLong(h, -20) & 0x80) == 0) return h;
        }
        return IntPtr.Zero;
    }

    public static void Type(string text) {
        var list = new List<INPUT>();
        foreach (char c in text) {
            list.Add(new INPUT { type = 1, ki = new KEYBDINPUT { wScan = c, dwFlags = 4 } });
            list.Add(new INPUT { type = 1, ki = new KEYBDINPUT { wScan = c, dwFlags = 4 | 2 } });
        }
        SendInput((uint)list.Count, list.ToArray(), Marshal.SizeOf(typeof(INPUT)));
        MarkOwn();
    }

    public static void Key(ushort vk) {
        var a = new[] { new INPUT { type = 1, ki = new KEYBDINPUT { wVk = vk } }, new INPUT { type = 1, ki = new KEYBDINPUT { wVk = vk, dwFlags = 2 } } };
        SendInput(2, a, Marshal.SizeOf(typeof(INPUT)));
        MarkOwn();
    }

    public static void Wheel(int delta) {
        var a = new[] { new INPUT { type = 0, mdata = delta, mflags = 0x0800 } };
        SendInput(1, a, Marshal.SizeOf(typeof(INPUT)));
        MarkOwn();
    }

    // 邪魔した窓（前に出た窓か、上に重なった窓）の持ち主のプロセス番号と題。最初の 1 つを残す（捨てた理由を後で見るため）
    public static string Intruder = "";
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
    static bool Note(IntPtr w) {
        if (Intruder.Length == 0) {
            uint pid; GetWindowThreadProcessId(w, out pid);
            var s = new System.Text.StringBuilder(200); GetWindowText(w, s, 200);
            string name = "?";
            try { name = Process.GetProcessById((int)pid).ProcessName; } catch (ArgumentException) { }
            Intruder = string.Format("{0}({1}) {2}", name, pid, s);
        }
        return false;
    }

    // 中央と四隅の近くで、一番上にある窓がこの窓で、前にあるか（bench-startup.ps1 と同じ）
    public static bool OnTop(IntPtr h) {
        var fg = GetForegroundWindow();
        if (fg != h) return Note(fg);
        RECT rc; GetWindowRect(h, out rc);
        int[] xs = { (rc.Left + rc.Right) / 2, rc.Left + 20, rc.Right - 20, rc.Left + 20, rc.Right - 20 };
        int[] ys = { (rc.Top + rc.Bottom) / 2, rc.Top + 20, rc.Top + 20, rc.Bottom - 20, rc.Bottom - 20 };
        for (int i = 0; i < xs.Length; i++) {
            var w = GetAncestor(WindowFromPoint(new POINT { X = xs[i], Y = ys[i] }), 2);
            if (w != h) return Note(w);
        }
        return true;
    }

    // ウィンドウに対する割合の欄を、画面の座標の長方形にする
    public static Rectangle Area(IntPtr h, double[] a) {
        RECT rc; GetWindowRect(h, out rc);
        int w = rc.Right - rc.Left, hh = rc.Bottom - rc.Top;
        int x0 = rc.Left + (int)(w * a[0]), y0 = rc.Top + (int)(hh * a[1]);
        return new Rectangle(x0, y0, rc.Left + (int)(w * a[2]) - x0, rc.Top + (int)(hh * a[3]) - y0);
    }

    // 撮る先の画像は使い回す（回すたびに作ると、GDI のメモリが追いつかず OutOfMemory になることがあった）
    static Bitmap shot;
    public static int[] Grab(Rectangle r) { return Grab(r, null); }
    public static int[] Grab(Rectangle r, int[] into) {
        if (shot == null || shot.Width != r.Width || shot.Height != r.Height) {
            if (shot != null) shot.Dispose();
            shot = new Bitmap(r.Width, r.Height, PixelFormat.Format32bppArgb);
        }
        using (var g = Graphics.FromImage(shot)) g.CopyFromScreen(r.Left, r.Top, 0, 0, shot.Size);
        var data = shot.LockBits(new Rectangle(0, 0, r.Width, r.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        var px = into ?? new int[r.Width * r.Height];
        Marshal.Copy(data.Scan0, px, 0, px.Length);
        shot.UnlockBits(data);
        return px;
    }

    public static void Save(Rectangle r, string path) {
        using (var bmp = new Bitmap(r.Width, r.Height, PixelFormat.Format32bppArgb)) {
            using (var g = Graphics.FromImage(bmp)) g.CopyFromScreen(r.Left, r.Top, 0, 0, bmp.Size);
            bmp.Save(path, ImageFormat.Png);
        }
    }

    public static int Diff(int[] a, int[] b) {
        int n = 0;
        for (int i = 0; i < a.Length; i++) if (a[i] != b[i]) n++;
        return n;
    }

    // 2 枚の画像で変わった行の範囲（上端, 下端）。変わっていなければ (-1, -1)
    public static int[] ChangedRows(int[] a, int[] b, int width) {
        int top = -1, bottom = -1;
        for (int i = 0; i < a.Length; i++) if (a[i] != b[i]) { int y = i / width; if (top < 0) top = y; bottom = y; }
        return new[] { top, bottom };
    }

    public class Hit {
        public double Ms = -1;   // 入れてから変わるまで（-1 は timeoutMs の間変わらなかった）
        public int Pixels;       // 変わった画素の数
        public int Grabs;        // 撮った回数
        public double GrabMs;    // 1 回撮る間隔（時刻の細かさ）
        public bool Interfered;  // 待つ間にほかの窓が前に出た・重なった
    }

    // 欄を撮り続け、base と minDiff 画素より多く違う画像が出るまでの時間。t0 は sw の時刻（入れた直前）
    public static Hit WaitChange(IntPtr h, Rectangle r, int[] baseline, Stopwatch sw, double t0, int minDiff, int timeoutMs) {
        var hit = new Hit();
        double start = sw.Elapsed.TotalMilliseconds;
        int[] cur = null;
        while (true) {
            cur = Grab(r, cur);
            double t = sw.Elapsed.TotalMilliseconds;
            CheckUser();
            hit.Grabs++;
            int d = Diff(baseline, cur);
            if (d > minDiff) { hit.Ms = t - t0; hit.Pixels = d; break; }
            if (t - t0 > timeoutMs) break;
        }
        hit.GrabMs = (sw.Elapsed.TotalMilliseconds - start) / hit.Grabs;
        if (!OnTop(h)) hit.Interfered = true;
        return hit;
    }

    // 欄の変化が settleMs の間止まるまで待つ。戻り値は { 最初に変わった時刻, 最後に変わった時刻 }（t0 から。変わらなければ -1）
    // baseline は入れる前に撮った画像（null なら今撮る）
    public static double[] WaitSettled(IntPtr h, Rectangle r, int[] baseline, Stopwatch sw, double t0, int minDiff, int settleMs, int timeoutMs, out bool interfered) {
        interfered = false;
        var prev = baseline ?? Grab(r);
        int[] cur = null, spare = null;
        double first = -1, last = -1;
        while (true) {
            cur = Grab(r, spare);
            double t = sw.Elapsed.TotalMilliseconds;
            CheckUser();
            if (!OnTop(h)) interfered = true;
            if (Diff(prev, cur) > minDiff) { if (first < 0) first = t - t0; last = t - t0; }
            spare = prev == baseline ? null : prev;
            prev = cur;
            if (last >= 0 && t - t0 - last >= settleMs) break;
            if (last < 0 && t - t0 >= settleMs * 2) break;
            if (t - t0 > timeoutMs) throw new Exception(string.Format("{0} ms たっても落ち着きません", timeoutMs));
            System.Threading.Thread.Sleep(2);
        }
        return new[] { first, last };
    }
}
'@
# 画面の位置を物理ピクセルでそろえる（drive.ps1 と同じ）
[void][JadeUi]::SetProcessDPIAware()

# ---------- 画面の鍵（bench-startup.ps1・drive.ps1 と同じ形: { repo, pid, at }） ----------
function Read-Lock { try { Get-Content $lockFile -Raw -Encoding UTF8 -ErrorAction Stop | ConvertFrom-Json } catch { $null } }
function Test-LockStale($lock) {
    if (-not $lock) { return $true }
    if ([int]$lock.pid -ne 0) { return -not (Get-Process -Id ([int]$lock.pid) -ErrorAction SilentlyContinue) }
    ((Get-Date) - [datetime]$lock.at).TotalSeconds -gt 120
}
function Get-ScreenLock {
    $deadline = (Get-Date).AddMinutes($LockWaitMin)
    while ($true) {
        try {
            $fs = [IO.File]::Open($lockFile, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
            $fs.Close()
            @{ repo = $repo; pid = $PID; at = (Get-Date).ToString('o') } | ConvertTo-Json | Set-Content $lockFile -Encoding UTF8
            return
        } catch [IO.IOException] {
            $lock = Read-Lock
            if (Test-LockStale $lock) { Remove-Item $lockFile -Force -ErrorAction SilentlyContinue; continue }
            if ((Get-Date) -gt $deadline) { throw "$LockWaitMin 分待っても画面の鍵が空きません（使っている作業ツリー: $($lock.repo)）" }
            Write-Output "画面を別の作業ツリーが使っています（$($lock.repo)）。空くまで待ちます"
            Start-Sleep -Seconds 10
        }
    }
}
function Remove-ScreenLock {
    $lock = Read-Lock
    if ($lock -and $lock.repo -eq $repo -and [int]$lock.pid -eq $PID) { Remove-Item $lockFile -Force -ErrorAction SilentlyContinue }
}

# ---------- プロセス（bench-startup.ps1 と同じ） ----------
function Get-Tree($rootPid) {
    $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId
    $ids = @($rootPid)
    $added = $true
    while ($added) {
        $added = $false
        foreach ($p in $all) {
            if ($ids -contains [int]$p.ParentProcessId -and -not ($ids -contains [int]$p.ProcessId)) { $ids += [int]$p.ProcessId; $added = $true }
        }
    }
    $ids
}

# 本体だけの値と、子孫（WebView2）を足した値
function Measure-Memory($rootPid) {
    $ws = 0; $priv = 0; $n = 0; $selfWs = 0; $selfPriv = 0
    foreach ($id in (Get-Tree $rootPid)) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if (-not $p) { continue }
        $ws += $p.WorkingSet64; $priv += $p.PrivateMemorySize64; $n++
        if ($id -eq $rootPid) { $selfWs = $p.WorkingSet64; $selfPriv = $p.PrivateMemorySize64 }
    }
    [pscustomobject]@{
        WsMB = [math]::Round($selfWs / 1MB, 1); PrivateMB = [math]::Round($selfPriv / 1MB, 1)
        TreeWsMB = [math]::Round($ws / 1MB, 1); TreePrivateMB = [math]::Round($priv / 1MB, 1); Procs = $n
    }
}

function Stop-Tree($rootPid) {
    $ids = Get-Tree $rootPid
    foreach ($id in $ids) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
    foreach ($id in $ids) { Wait-Process -Id $id -Timeout 10 -ErrorAction SilentlyContinue }
}

function Remove-Dir($dir) {
    for ($i = 0; (Test-Path $dir); $i++) {
        try { Remove-Item $dir -Recurse -Force -ErrorAction Stop }
        catch { if ($i -ge 20) { throw }; Start-Sleep -Milliseconds 500 }
    }
}

# ---------- 測るメモ ----------
function Write-Note($path, $text) { [IO.File]::WriteAllText($path, $text, (New-Object Text.UTF8Encoding $false)) }

function New-KeysVault($dir) {
    New-Item -ItemType Directory -Force $dir | Out-Null
    $line = '測定用の本文です。The quick brown fox jumps over the lazy dog. 打鍵から描画までの時間を測る行。'
    $small = @('# 小さいメモ', '') + @(1..40 | ForEach-Object { "$_ $line" })
    Write-Note (Join-Path $dir '小さいメモ.md') ($small -join "`n")
    # 約 68 万字・9002 行（S3 で数えた Vault で一番大きいメモ 58 万 9 千字より少し大きい）
    $big = @('# 大きいメモ', '') + @(1..9000 | ForEach-Object { "$_ $line" })
    Write-Note (Join-Path $dir '大きいメモ.md') ($big -join "`n")
}

function New-DiagramsVault($dir) {
    New-Item -ItemType Directory -Force $dir | Out-Null
    $with = @('# 図50', ''); $without = @('# 図なし', '')
    foreach ($i in 1..50) {
        $para = "段落 $i。図の前後に本文がある。The quick brown fox jumps over the lazy dog. 図を描く時間とスクロールの引っかかりを測る。"
        $chart = @("flowchart LR", "  A$i[開始 $i] --> B$i{判定 $i}", "  B$i -->|はい| C$i[処理 $i]", "  B$i -->|いいえ| D$i[終了 $i]", "  C$i --> D$i")
        $with += @("## 節 $i", '', $para, $para, '', '```mermaid') + $chart + @('```', '')
        $without += @("## 節 $i", '', $para, $para, '', '```text') + $chart + @('```', '')
    }
    Write-Note (Join-Path $dir '図50.md') ($with -join "`n")
    Write-Note (Join-Path $dir '図なし.md') ($without -join "`n")
}

# ---------- 1 回分 ----------
# 本体の窓。Electron 版は描画を子のプロセスで行うが、窓は起動したプロセスが持つ
function Get-MainWindow($p) {
    if ($p.ProcessName -ne 'Jade') { return [JadeUi]::MainOf($p.Id) }
    $p.Refresh()
    $p.MainWindowHandle
}

function Start-App($exePath, $label) {
    # window は 2 回目以降の起動を測るので、exe ごとに同じ Vault の写しと APPDATA を使い続ける（読み込みのキャッシュも効く）
    $reuse = $Scene -eq 'window'
    $dir = if ($reuse) { Join-Path $work ($label -replace '-[^-]+$', '') } else { Join-Path $work $label }
    if (-not ($reuse -and (Test-Path $dir))) { Remove-Dir $dir }
    $vaultCopy = Join-Path $dir 'Vault'
    $appData = Join-Path $dir 'AppData'
    New-Item -ItemType Directory -Force $appData | Out-Null
    if ($UiState) {
        New-Item -ItemType Directory -Force (Join-Path $appData 'jade-gpui') | Out-Null
        Copy-Item $UiState (Join-Path $appData 'jade-gpui\ui-state.json')
    }
    switch ($Scene) {
        'keys' { New-KeysVault $vaultCopy }
        'diagrams' { New-DiagramsVault $vaultCopy }
        default { if (-not (Test-Path $vaultCopy)) { robocopy $Vault $vaultCopy /E /NFL /NDL /NJH /NJS /NP | Out-Null } }
    }
    # この PowerShell の中だけで変える。ユーザーの設定・下書き・キャッシュに触れない
    $env:APPDATA = $appData
    $env:LOCALAPPDATA = $appData
    $env:KM_TEST_USER_DATA = Join-Path $appData 'Jade'
    $env:JADE_WEBVIEW_TRACE = Join-Path $out "$label-webview.txt"
    $env:JADE_STARTUP_TRACE = Join-Path $out "$label-startup.txt"
    $screen = [Windows.Forms.SystemInformation]::VirtualScreen
    [void][JadeUi]::SetCursorPos($screen.Right - 1, $screen.Bottom - 1); [JadeUi]::MarkOwn()
    if ($exePath -eq 'electron') {
        # Electron 版: データの置き場所をテスト用の環境変数で一時フォルダに向け、開くフォルダ（roots.json）を書く（bench-startup.ps1 と同じ）
        New-Item -ItemType Directory -Force $env:KM_TEST_USER_DATA | Out-Null
        ConvertTo-Json -InputObject @(@{ name = 'Vault'; dir = $vaultCopy }) -Compress |
            Set-Content (Join-Path $env:KM_TEST_USER_DATA 'roots.json') -Encoding UTF8
    }
    # 起動から見える窓が出るまで（Start-Process の直前から。R25）。アプリの記録（JADE_STARTUP_TRACE）は Unix 時刻で合わせる
    $spawnWall = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $spawnSw = [Diagnostics.Stopwatch]::StartNew()
    if ($exePath -eq 'electron') {
        $p = Start-Process (Join-Path $ElectronDir 'Jade.exe') -PassThru
    } else {
        $p = Start-Process $exePath -ArgumentList ('"' + $vaultCopy + '"') -PassThru
    }
    $visibleMs = [JadeUi]::WaitVisible($p.Id, $spawnSw, 30000)
    $deadline = (Get-Date).AddSeconds(30)
    while (($h = Get-MainWindow $p) -eq [IntPtr]::Zero) {
        if ((Get-Date) -gt $deadline) { throw "${label}: ウィンドウが出ません" }
        Start-Sleep -Milliseconds 50
    }
    [JadeUi]::Front($h)
    Start-Sleep -Milliseconds 300
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $bad = $false
    [void][JadeUi]::WaitSettled($h, [JadeUi]::Area($h, [double[]](0, 0, 1, 1)), $null, $sw, 0, 400, 2000, 60000, [ref]$bad)
    [pscustomobject]@{ P = $p; H = $h; Dir = $dir; Sw = $sw; SpawnWall = $spawnWall; VisibleMs = $visibleMs }
}

function Open-Note($app, $name) {
    [JadeUi]::Front($app.H)
    [Windows.Forms.SendKeys]::SendWait('^p'); [JadeUi]::MarkOwn()
    Start-Sleep -Milliseconds 500
    [JadeUi]::Type($name)
    Start-Sleep -Milliseconds 700
    $area = [JadeUi]::Area($app.H, $bodyArea)
    # SendWait はアプリが受け取るまで待つので、描いた後に戻ることがある。入れる前に撮り、SendInput で送る
    $base = [JadeUi]::Grab($area)
    $t0 = $app.Sw.Elapsed.TotalMilliseconds
    [JadeUi]::Key(0x0D)
    $bad = $false
    $settle = if ($Scene -eq 'diagrams') { 3000 } else { 1500 }
    $r = [JadeUi]::WaitSettled($app.H, $area, $base, $app.Sw, $t0, 400, $settle, 60000, [ref]$bad)
    # 図は WebView2 を起こしてから裏で描くので、起こすのが遅いと、止まって見える間に終わってしまう。
    # 描いた記録（JADE_WEBVIEW_TRACE の batch の行）が出るまで待ち、その後の変化が止まるまでを図が出るまでの時間とする
    $drawn = -1
    if ($name -eq '図50') {
        $deadline = (Get-Date).AddSeconds(30)
        while (-not (Select-String -Path $env:JADE_WEBVIEW_TRACE -Pattern '^batch' -Quiet -ErrorAction SilentlyContinue)) {
            if ((Get-Date) -gt $deadline) { throw "図が 30 秒たっても描かれません" }
            Start-Sleep -Milliseconds 50
        }
        $bad2 = $false
        $r2 = [JadeUi]::WaitSettled($app.H, $area, $null, $app.Sw, $t0, 400, 1500, 60000, [ref]$bad2)
        if ($bad2) { $bad = $true }
        $drawn = [math]::Max($r[1], $r2[1])
    }
    [pscustomobject]@{ FirstMs = [math]::Round($r[0], 1); LastMs = [math]::Round($r[1], 1); DrawnMs = [math]::Round($drawn, 1); Interfered = $bad }
}

function Get-Stats($xs) {
    $s = @($xs | Sort-Object)
    if (-not $s.Count) { return [pscustomobject]@{ Median = -1; P95 = -1; Max = -1; Min = -1 } }
    $med = if ($s.Count % 2) { $s[[int][math]::Floor($s.Count / 2)] } else { ($s[$s.Count / 2 - 1] + $s[$s.Count / 2]) / 2 }
    [pscustomobject]@{ Median = [math]::Round($med, 1); P95 = [math]::Round($s[[int][math]::Ceiling($s.Count * 0.95) - 1], 1); Max = [math]::Round($s[-1], 1); Min = [math]::Round($s[0], 1) }
}

# 1 文字ずつ打つ。打つ行の帯は、最初の 1 文字（数えない）で変わった行から決める
function Measure-Keys($app, $label, $note) {
    $open = Open-Note $app $note
    [Windows.Forms.SendKeys]::SendWait('^{HOME}{DOWN}{DOWN}{DOWN}{HOME}'); [JadeUi]::MarkOwn()
    Start-Sleep -Milliseconds 500
    $area = [JadeUi]::Area($app.H, $bodyArea)
    $before = [JadeUi]::Grab($area)
    [JadeUi]::Type('x')
    Start-Sleep -Milliseconds 500
    $rows = [JadeUi]::ChangedRows($before, [JadeUi]::Grab($area), $area.Width)
    if ($rows[0] -lt 0) {
        # ほかの窓にキーを取られたときにも起きるので、画面を残して、この回を捨てる（続けば -MaxDiscard で止まる）
        [JadeUi]::Save([JadeUi]::Area($app.H, [double[]](0, 0, 1, 1)), (Join-Path $out "$label-$note-nochange.png"))
        if (-not [JadeUi]::Intruder) { [JadeUi]::Intruder = "打っても本文が変わらない（$label-$note-nochange.png）" }
        return [pscustomobject]@{ Note = $note; Open = $open; Stats = (Get-Stats @()); Miss = $Keys; GrabMs = -1; Interfered = $true }
    }
    $band = New-Object Drawing.Rectangle $area.Left, ($area.Top + [math]::Max(0, $rows[0] - 4)), $area.Width, ($rows[1] - $rows[0] + 9)
    $rnd = New-Object Random 1
    $ms = @(); $bad = $open.Interfered; $grab = @(); $miss = 0
    for ($k = 1; $k -le $Keys; $k++) {
        $base = [JadeUi]::Grab($band)
        $t0 = $app.Sw.Elapsed.TotalMilliseconds
        [JadeUi]::Type('a')
        $hit = [JadeUi]::WaitChange($app.H, $band, $base, $app.Sw, $t0, 30, 1000)
        if ($hit.Interfered) { $bad = $true }
        if ($hit.Ms -lt 0) { $miss++ } else { $ms += $hit.Ms }
        $grab += $hit.GrabMs
        $script:samples += [pscustomobject]@{ label = $label; exe = $app.Name; note = $note; i = $k; ms = [math]::Round($hit.Ms, 2); pixels = $hit.Pixels; grab_ms = [math]::Round($hit.GrabMs, 2) }
        # 画面の書き換えの周期（240 Hz で約 4 ms）と打つ時刻がそろわないよう、間を少し揺らす
        Start-Sleep -Milliseconds (120 + $rnd.Next(0, 40))
    }
    [JadeUi]::Save($area, (Join-Path $out "$label-$note.png"))
    $st = Get-Stats $ms
    [pscustomobject]@{ Note = $note; Open = $open; Stats = $st; Miss = $miss; GrabMs = (Get-Stats $grab).Median; Interfered = $bad }
}

# ホイールを 1 目盛りずつ回す。300 ms 変わらない目盛りが 3 つ続いたら文末と見なして止める
function Measure-Scroll($app, $label, $note) {
    $band = [JadeUi]::Area($app.H, $scrollArea)
    $body = [JadeUi]::Area($app.H, $bodyArea)
    [void][JadeUi]::SetCursorPos($body.Left + [int]($body.Width / 2), $body.Top + [int]($body.Height / 2)); [JadeUi]::MarkOwn()
    Start-Sleep -Milliseconds 300
    $ms = @(); $bad = $false; $still = 0; $grab = @(); $n = 0; $miss = 0
    for ($k = 1; $k -le $Notches -and $still -lt 3; $k++) {
        $whole = [JadeUi]::Grab($body)
        $base = [JadeUi]::Grab($band)
        $t0 = $app.Sw.Elapsed.TotalMilliseconds
        [JadeUi]::Wheel(-120)
        $hit = [JadeUi]::WaitChange($app.H, $band, $base, $app.Sw, $t0, 200, 300)
        if ($hit.Interfered) { $bad = $true }
        if ($hit.Ms -ge 0) { $still = 0; $ms += $hit.Ms; $n++ }
        # 帯が本文の空いた所にかかると、動いても変わらない。欄全体も変わっていなければ文末と見なす
        elseif ([JadeUi]::Diff($whole, [JadeUi]::Grab($body)) -gt 200) { $still = 0; $miss++ }
        else { $still++ }
        $grab += $hit.GrabMs
        $script:samples += [pscustomobject]@{ label = $label; exe = $app.Name; note = "$note-scroll"; i = $k; ms = [math]::Round($hit.Ms, 2); pixels = $hit.Pixels; grab_ms = [math]::Round($hit.GrabMs, 2) }
        $wait = 50 - ($app.Sw.Elapsed.TotalMilliseconds - $t0)
        if ($wait -gt 0) { Start-Sleep -Milliseconds ([int]$wait) }
    }
    [JadeUi]::Save($body, (Join-Path $out "$label-$note-end.png"))
    $st = Get-Stats $ms
    [pscustomobject]@{ Stats = $st; Notches = $n; Miss = $miss; Hitches = @($ms | Where-Object { $_ -gt 50 }).Count; GrabMs = (Get-Stats $grab).Median; Interfered = $bad }
}

# ユーザーが同じ PC で打っている・動かしている間は、測り始めない（最後の入力から 2 秒あくまで。合わせて 10 分まで）。
#   測っている最中は待たない（待つと数が狂う）。代わりに、その回にユーザーの入力があれば捨てて測り直す
$script:idleBudgetMs = 600000
function Wait-UserIdle {
    $waited = $false
    while ($script:idleBudgetMs -gt 0 -and [JadeUi]::IsUser() -and [JadeUi]::IdleMs() -lt 2000) {
        if (-not $waited) { Write-Host 'ユーザーが操作しているので、手が止まるのを待ちます'; $waited = $true }
        Start-Sleep -Milliseconds 250
        $script:idleBudgetMs -= 250
    }
}

function Measure-Once($exePath, $name, $label) {
    Wait-UserIdle
    [JadeUi]::MarkOwn()
    [JadeUi]::UserInput = $false
    $load = (Get-Counter '\Processor(_Total)\% Processor Time', '\Memory\Available MBytes' -SampleInterval 1 -MaxSamples 1).CounterSamples
    $app = Start-App $exePath $label
    # 起動して前に出るまでの間の記録は数えない
    [JadeUi]::Intruder = ''
    $app | Add-Member Name $name
    $row = [ordered]@{ label = $label; exe = $name; cpu_pct_before = [math]::Round($load[0].CookedValue, 0); avail_mb_before = [math]::Round($load[1].CookedValue, 0) }
    $bad = $false
    try {
        switch ($Scene) {
            'keys' {
                foreach ($note in '小さいメモ', '大きいメモ') {
                    $r = Measure-Keys $app $label $note
                    $k = if ($note -eq '小さいメモ') { 'small' } else { 'big' }
                    $row["${k}_open_ms"] = $r.Open.LastMs
                    $row["${k}_median_ms"] = $r.Stats.Median; $row["${k}_p95_ms"] = $r.Stats.P95; $row["${k}_max_ms"] = $r.Stats.Max
                    $row["${k}_miss"] = $r.Miss; $row["${k}_grab_ms"] = $r.GrabMs
                    if ($r.Interfered) { $bad = $true }
                }
            }
            'diagrams' {
                foreach ($note in '図なし', '図50') {
                    $k = if ($note -eq '図なし') { 'plain' } else { 'mermaid' }
                    $o = Open-Note $app $note
                    $row["${k}_first_ms"] = $o.FirstMs; $row["${k}_settled_ms"] = $o.LastMs
                    if ($note -eq '図50') { $row.mermaid_drawn_ms = $o.DrawnMs }
                    $s = Measure-Scroll $app $label $note
                    $row["${k}_scroll_median_ms"] = $s.Stats.Median; $row["${k}_scroll_p95_ms"] = $s.Stats.P95; $row["${k}_scroll_max_ms"] = $s.Stats.Max
                    $row["${k}_notches"] = $s.Notches; $row["${k}_hitches"] = $s.Hitches; $row["${k}_miss"] = $s.Miss; $row["${k}_grab_ms"] = $s.GrabMs
                    if ($o.Interfered -or $s.Interfered) { $bad = $true }
                }
                $m = Measure-Memory $app.P.Id
                $row.private_mb = $m.PrivateMB; $row.tree_private_mb = $m.TreePrivateMB; $row.procs = $m.Procs
            }
            'window' {
                $row.window_ms = [math]::Round($app.VisibleMs, 1)
                # アプリの記録の区切りを、起動の直前からの時刻にする（列は t_<区切りの名前>）
                $trace = Join-Path $out "$label-startup.txt"
                if (Test-Path $trace) {
                    foreach ($line in Get-Content $trace) {
                        $wall, $null, $what = $line -split "`t"
                        $row["t_$what"] = [long]$wall - $app.SpawnWall
                    }
                }
                # 閉じる操作で終わらせる（キャッシュなどを書かせる）。トレイに隠れたら下で止める
                [void][JadeUi]::PostMessage($app.H, 0x0010, [IntPtr]0, [IntPtr]0)
                Start-Sleep -Seconds 2
            }
            'tray' {
                Start-Sleep -Seconds 3
                # メモリは画面に何が重なっても変わらないので、ほかの窓に邪魔されても捨てない（重なった窓は intruder に残す）
                [void][JadeUi]::OnTop($app.H)
                $m = Measure-Memory $app.P.Id
                $row.shown_ws_mb = $m.WsMB; $row.shown_private_mb = $m.PrivateMB
                [void][JadeUi]::PostMessage($app.H, 0x0010, [IntPtr]0, [IntPtr]0) # WM_CLOSE（× と同じ道）
                $hidAt = Get-Date
                Start-Sleep -Milliseconds 500
                if ([JadeUi]::IsWindowVisible($app.H)) { throw "${label}: WM_CLOSE で隠れません" }
                if ($app.P.HasExited) { throw "${label}: WM_CLOSE で終わりました（トレイに残りません）" }
                foreach ($sec in 3, 10, 30) {
                    $wait = $hidAt.AddSeconds($sec) - (Get-Date)
                    if ($wait.TotalMilliseconds -gt 0) { Start-Sleep -Milliseconds ([int]$wait.TotalMilliseconds) }
                    $m = Measure-Memory $app.P.Id
                    $row["hidden${sec}_ws_mb"] = $m.WsMB; $row["hidden${sec}_private_mb"] = $m.PrivateMB; $row["hidden${sec}_procs"] = $m.Procs
                }
            }
        }
    } finally {
        Stop-Tree $app.P.Id
        if ($Scene -ne 'window') { Remove-Dir $app.Dir }
    }
    [JadeUi]::CheckUser()
    if ([JadeUi]::UserInput) {
        $bad = $true
        if (-not [JadeUi]::Intruder) { [JadeUi]::Intruder = 'ユーザーの入力' }
    }
    $row.interfered = $bad
    $row.intruder = [JadeUi]::Intruder
    [JadeUi]::Intruder = ''
    [pscustomobject]$row
}

function Invoke-Run($exePath, $name, $label) {
    for ($try = 1; ; $try++) {
        $r = Measure-Once $exePath $name $label
        if (-not $r.interfered) { return $r }
        $r.label = "$label-discard$try"
        foreach ($s in $script:samples) { if ($s.label -eq $label) { $s.label = $r.label } }
        $script:results += $r
        Write-Host "$($r.label): ほかの窓に邪魔されたので捨てて測り直します（$($r.intruder)）"
        if ($try -ge $MaxDiscard) { throw "$label は $MaxDiscard 回続けて邪魔されました" }
    }
}

# 項目ごとに、exe ごとの回の中央値・最小・最大。捨てた回は数えない
function Write-Summary($rows) {
    $rs = @($rows | Where-Object { $_.label -notmatch 'discard|warmup' })
    $keys = $rs[0].PSObject.Properties.Name | Where-Object { $_ -notin 'label', 'exe', 'interfered' }
    foreach ($e in ($rs | ForEach-Object exe | Select-Object -Unique)) {
        $mine = @($rs | Where-Object exe -eq $e)
        foreach ($k in $keys) {
            # Electron 版には無い列（アプリの記録の区切り）は空なので数えない
            $st = Get-Stats @($mine | ForEach-Object { $_.$k } | Where-Object { "$_" -ne '' } | ForEach-Object { [double]$_ })
            Write-Output ("{0} {1}: 中央値 {2} / 最小 {3} / 最大 {4} （{5} 回）" -f $e, $k, $st.Median, $st.Min, $st.Max, $mine.Count)
        }
    }
}

# ---------- 本体 ----------
if ($Report) {
    Write-Summary (Import-Csv (Join-Path $Report 'results.tsv') -Delimiter "`t" -Encoding UTF8)
    return
}
if (-not $Scene) { throw '-Scene keys・diagrams・tray のどれかを付けてください' }
# -File で呼ぶと、並びは「a,b」の 1 つの文字になって届く
$Exe = @($Exe | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
if (-not $Exe.Count) { $Exe = @(Join-Path $repo 'target\release\jade-gpui.exe') }
foreach ($e in $Exe) { if ($e -ne 'electron' -and -not (Test-Path $e)) { throw "exe がありません: $e" } }
if ($Exe -contains 'electron' -and -not (Test-Path (Join-Path $ElectronDir 'Jade.exe'))) { throw "Electron 版がありません: $ElectronDir" }
New-Item -ItemType Directory -Force $out | Out-Null
$script:results = @()
$script:samples = @()

Get-ScreenLock
try {
    if ($Scene -eq 'window') {
        # 空回し: Vault の写しと APPDATA を作り、読み込みのキャッシュを書かせる（値は残すが集計しない）
        foreach ($e in $Exe) {
            $name = [IO.Path]::GetFileNameWithoutExtension($e)
            $script:results += Invoke-Run $e $name "$name-warmup"
        }
    }
    for ($i = 1; $i -le $Runs; $i++) {
        foreach ($e in $Exe) {
            $name = [IO.Path]::GetFileNameWithoutExtension($e)
            $r = Invoke-Run $e $name "$name-$i"
            $script:results += $r
            Write-Output (($r.PSObject.Properties | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ' ')
        }
    }
} finally {
    Remove-ScreenLock
    if ($Scene -eq 'window') { foreach ($e in $Exe) { Remove-Dir (Join-Path $work ([IO.Path]::GetFileNameWithoutExtension($e))) } }
    if ($script:results.Count) { $script:results | Export-Csv (Join-Path $out 'results.tsv') -Delimiter "`t" -NoTypeInformation -Encoding UTF8 }
    if ($script:samples.Count) { $script:samples | Export-Csv (Join-Path $out 'samples.tsv') -Delimiter "`t" -NoTypeInformation -Encoding UTF8 }
}
Write-Summary $script:results
Write-Output "結果: $out"
