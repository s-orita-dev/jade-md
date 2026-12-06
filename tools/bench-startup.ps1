# 起動から一覧が出るまでの時間・メモリの使用量（作業セット）・全文検索 1 回の時間を、jade-gpui と Electron 版で測る（docs/PERF.md）。
#
#   powershell -NoProfile -File tools\bench-startup.ps1 -App gpui
#   powershell -NoProfile -File tools\bench-startup.ps1 -App electron
#   powershell -NoProfile -File tools\bench-startup.ps1 -Report .audit\bench\<時刻>-<アプリ>   … 残した結果の集計だけを出す
#
# 測り方（両方のアプリで同じ。アプリの中には手を入れず、外から画面を見て測る）
#   - 時計は Start-Process の直前に動かす。ウィンドウの画像を撮り続け、前の画像と比べて変わった画素を数える。
#     一覧が出た時刻は、次の 2 つがそろった最後の変化の時刻。
#       1. ツリーの欄（$treeArea）に、背景と違う画素が -MinInk より多くある（読み込み中の画面は、長く止まっていても数えない）
#       2. -MinChange 画素より多く変わった最後の時刻から、-SettleMs の間変わらない（カーソルの点滅は数えない）
#     その時刻の画像を残すので、一覧が出ていることを目で確かめてから値を使う。
#   - メモリは作業セット。Electron 版は、起動したプロセスとその子孫（描画・GPU など）の合計。
#     一覧が出た直後は読み込みの後片付けの途中で揺れるので、一覧が出てから 10 秒たった時点の値（ws_idle_mb）を使う。
#     作業セットはほかのプロセスと分け合うページも数えるので、専用のメモリ（Private Bytes）の合計も残す。
#   - 検索は Ctrl+Shift+F で検索欄に移り、語をまとめて 1 回の SendInput で入れる。入れた時刻から、画面の最後の変化までを測る。
#     Electron 版は打ち終わりから 150ms 待って検索する（renderer/list.js の SEARCH_DELAY）ので、その分も含む。
#   - 初回（cold）は、回ごとに Vault とアプリを robocopy /J で新しいフォルダへ写し、APPDATA も空にする。
#     管理者の権限が無いと OS のファイルキャッシュを捨てられない。この PC では、新しいファイルを初めて開くときの
#     Defender の検査の方が重く、初回の時間はほぼその検査で決まる（docs/PERF.md）。
#     2 回目以降（warm）は、同じ写しと APPDATA で 1 回空回ししてから測る。
#   - ほかの窓が前に出た・上に重なった回は、その窓の画素まで変化に数えてしまうので、捨てて測り直す（3 回まで）。
#
# 画面とキーボードは 1 組しかないので、.claude/skills/verify/scripts/drive.ps1 と同じ画面の鍵
# （%TEMP%\jade-verify-screen.lock）を取ってから測り、終わったら返す。鍵の pid はこの PowerShell にする
# （回の間でアプリが終わっても、鍵が古いと見なされないように）。
# 結果は <リポジトリ>\.audit\bench\<時刻>-<アプリ>\（git の外）に、results.tsv・回ごとの画像・一覧の画像の一覧表を残す。
param(
    [ValidateSet('', 'gpui', 'electron')]
    [string]$App = '',
    # 残した結果のフォルダ。付けると測らずに、その results.tsv の集計だけを出す
    [string]$Report = '',
    [int]$Runs = 5,
    [ValidateSet('both', 'cold', 'warm')]
    [string]$Mode = 'both',
    # gen_vault で作った Vault。無ければ作る（20000 件・種 1）
    [string]$Vault = (Join-Path $env:TEMP 'jade-bench\master-20000'),
    [string]$GpuiExe = '',
    [string]$ElectronDir = 'C:\projects\Jade\dist\win-unpacked',
    [string]$Query = '測定用キーワード',
    [int]$MinChange = 400,
    [int]$SettleMs = 3000,
    [int]$TimeoutMs = 120000,
    # ツリーの欄に、背景と違う画素がこの数より多く出たら、一覧が出たと見なす
    [int]$MinInk = 3000
)
$ErrorActionPreference = 'Stop'

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not $GpuiExe) { $GpuiExe = Join-Path $repo 'target\release\jade-gpui.exe' }
$work = Join-Path $env:TEMP "jade-bench\$App"
$lockFile = Join-Path $env:TEMP 'jade-verify-screen.lock'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$out = Join-Path $repo ".audit\bench\$stamp-$App"
# ツリーの行が並ぶ欄（ウィンドウの幅・高さに対する割合 x0,y0,x1,y1）。両方のアプリの既定のウィンドウの画像から決めた。
# 上端は件数の行より下にする（gpui は読み込み中も「0 件」の行を出すため）
$treeArea = if ($App -eq 'gpui') { [double[]](0.02, 0.25, 0.20, 0.65) } else { [double[]](0.06, 0.25, 0.27, 0.65) }

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -ReferencedAssemblies System.Drawing, System.Windows.Forms @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class JadeBench {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT r, int size);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint flags);
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    // INPUT の共用体は MOUSEINPUT が一番大きいので、その大きさに合わせる（drive.ps1 と同じ）
    [StructLayout(LayoutKind.Explicit, Size = 40)] struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public KEYBDINPUT ki; }

    public static void Front(IntPtr h) {
        // 別のアプリが前にあると SetForegroundWindow が効かないので、Alt を押して離してから呼ぶ（drive.ps1 と同じ）
        keybd_event(0x12, 0, 0, UIntPtr.Zero);
        keybd_event(0x12, 0, 2, UIntPtr.Zero);
        ShowWindow(h, 9);
        SetForegroundWindow(h);
    }

    // 文字をまとめて 1 回の SendInput で送る（1 文字ずつ待つと、アプリが打つたびに検索し直すため）
    public static void TypeAll(string text) {
        var list = new List<INPUT>();
        foreach (char c in text) {
            list.Add(new INPUT { type = 1, ki = new KEYBDINPUT { wScan = c, dwFlags = 4 } });
            list.Add(new INPUT { type = 1, ki = new KEYBDINPUT { wScan = c, dwFlags = 4 | 2 } });
        }
        SendInput((uint)list.Count, list.ToArray(), Marshal.SizeOf(typeof(INPUT)));
    }

    public class Result {
        public long WindowMs = -1;     // ウィンドウが出た時刻
        public long LastChangeMs = -1; // MinChange 画素より多く変わった最後の時刻
        public long InkMs = -1;        // ツリーの欄に文字が初めて出た時刻（欄を見ないときは -1）
        public int Frames;             // 撮った画像の数
        public double FrameMs;         // 1 枚あたりの間隔（時刻の細かさ）
        public string Timeline = "";   // 変わった時刻と画素の数（t:画素,…）
        public long InterferedMs = -1; // 一度前に出たあとで、前でなくなった・ほかの窓が上に重なった最初の時刻（-1 は無し）
    }

    // 見えている枠（GetWindowRect は見えないリサイズの縁と影を含み、そこに後ろの窓の変化が写って、画面の変化に数えてしまう）
    static bool VisibleRect(IntPtr h, out RECT rc) {
        if (DwmGetWindowAttribute(h, 9, out rc, Marshal.SizeOf(typeof(RECT))) == 0) return true; // DWMWA_EXTENDED_FRAME_BOUNDS
        return GetWindowRect(h, out rc);
    }

    // 中央と四隅の近くで、一番上にある窓がこの窓か（通知などが上に重なると、その画素も変化に数えてしまうため）
    static bool OnTop(IntPtr h, RECT rc) {
        int[] xs = { (rc.Left + rc.Right) / 2, rc.Left + 20, rc.Right - 20, rc.Left + 20, rc.Right - 20 };
        int[] ys = { (rc.Top + rc.Bottom) / 2, rc.Top + 20, rc.Top + 20, rc.Bottom - 20, rc.Bottom - 20 };
        for (int i = 0; i < xs.Length; i++) {
            var w = WindowFromPoint(new POINT { X = xs[i], Y = ys[i] });
            if (GetAncestor(w, 2) != h) return false;
        }
        return true;
    }

    static IntPtr WindowOf(int pid) {
        try {
            var p = Process.GetProcessById(pid);
            p.Refresh();
            return p.MainWindowHandle;
        } catch (ArgumentException) {
            throw new Exception(string.Format("プロセス {0} が終わりました", pid));
        }
    }

    // 欄（ウィンドウに対する割合 x0,y0,x1,y1）の中で、一番多い色（背景）と違う画素の数
    static int Ink(int[] px, int w, int h, double[] area) {
        int x0 = (int)(w * area[0]), y0 = (int)(h * area[1]), x1 = (int)(w * area[2]), y1 = (int)(h * area[3]);
        var counts = new Dictionary<int, int>();
        for (int y = y0; y < y1; y += 3) for (int x = x0; x < x1; x += 3) {
            int c = px[y * w + x], n; counts.TryGetValue(c, out n); counts[c] = n + 1;
        }
        int bg = 0, best = -1;
        foreach (var kv in counts) if (kv.Value > best) { best = kv.Value; bg = kv.Key; }
        int ink = 0;
        for (int y = y0; y < y1; y++) for (int x = x0; x < x1; x++) if (px[y * w + x] != bg) ink++;
        return ink;
    }

    // pid のウィンドウを撮り続け、変化が settleMs の間止まるまで待つ。時刻はすべて sw の経過時間
    //   since … この時刻より前の変化は数えない（検索では、語を入れた時刻）
    //   inkArea・minInk … この欄に minInk 画素より多く文字が出るまでは、止まっていても終わらない
    //                      （読み込み中の画面が長く変わらないときに、一覧が出る前で終わらないため）。null なら見ない
    //   lastPng … 最後に変わった時の画像を保存する先
    public static Result WaitSettled(int pid, Stopwatch sw, long since, int minChange, int settleMs, int timeoutMs, double[] inkArea, int minInk, string lastPng) {
        var r = new Result();
        var timeline = new System.Text.StringBuilder();
        int[] prev = null; int prevW = 0, prevH = 0;
        Bitmap lastFrame = null;
        long lastFront = -10000;
        bool everFront = false;
        long start = sw.ElapsedMilliseconds;
        IntPtr h = IntPtr.Zero;
        while (true) {
            long now = sw.ElapsedMilliseconds;
            if (now - start > timeoutMs) throw new Exception(string.Format("{0} ms たっても落ち着きません（{1}）", timeoutMs, timeline));
            if (h == IntPtr.Zero) {
                h = WindowOf(pid);
                if (h == IntPtr.Zero) { System.Threading.Thread.Sleep(5); continue; }
                if (r.WindowMs < 0) r.WindowMs = now;
            }
            if (GetForegroundWindow() != h && now - lastFront > 500) { Front(h); lastFront = now; }
            RECT rc;
            if (!VisibleRect(h, out rc)) { h = IntPtr.Zero; continue; }
            int w = rc.Right - rc.Left, hh = rc.Bottom - rc.Top;
            if (w <= 0 || hh <= 0) { System.Threading.Thread.Sleep(5); continue; }
            var bmp = new Bitmap(w, hh, PixelFormat.Format32bppArgb);
            using (var g = Graphics.FromImage(bmp)) g.CopyFromScreen(rc.Left, rc.Top, 0, 0, bmp.Size);
            long t = sw.ElapsedMilliseconds;
            var data = bmp.LockBits(new Rectangle(0, 0, w, hh), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            var cur = new int[w * hh];
            Marshal.Copy(data.Scan0, cur, 0, cur.Length);
            bmp.UnlockBits(data);
            r.Frames++;
            int diff;
            if (prev == null || w != prevW || hh != prevH) diff = cur.Length;
            else { diff = 0; for (int i = 0; i < cur.Length; i++) if (cur[i] != prev[i]) diff++; }
            prev = cur; prevW = w; prevH = hh;
            // カーソルの点滅（数十画素）は記録しない
            if (diff > 50 && timeline.Length < 30000) timeline.AppendFormat("{0}:{1},", t, diff);
            // 文字は、このウィンドウが前にある画像でだけ見る（前に出る前の画像には、ほかのアプリが写るため）。
            // 文字が消えたら数え直す。InkMs は、最後まで続いた「文字がある」の始まり
            bool front = GetForegroundWindow() == h && OnTop(h, rc);
            if (front) everFront = true;
            else if (everFront && r.InterferedMs < 0) r.InterferedMs = t;
            bool inked = inkArea != null && front && Ink(cur, w, hh, inkArea) > minInk;
            if (!inked) r.InkMs = -1;
            else if (r.InkMs < 0) r.InkMs = t;
            if (diff > minChange && t >= since) {
                r.LastChangeMs = t;
                if (lastFrame != null) lastFrame.Dispose();
                lastFrame = bmp;
            } else {
                bmp.Dispose();
            }
            bool ready = inkArea == null || r.InkMs >= 0;
            if (ready && r.LastChangeMs >= 0 && t - r.LastChangeMs >= settleMs) break;
        }
        r.FrameMs = (double)(sw.ElapsedMilliseconds - start) / r.Frames;
        r.Timeline = timeline.ToString();
        if (lastFrame != null) { lastFrame.Save(lastPng, ImageFormat.Png); lastFrame.Dispose(); }
        return r;
    }
}
'@
# 画面の位置を物理ピクセルでそろえる（drive.ps1 と同じ）
[void][JadeBench]::SetProcessDPIAware()

# ---------- 画面の鍵（drive.ps1 と同じ形: { repo, pid, at }） ----------
function Read-Lock { try { Get-Content $lockFile -Raw -Encoding UTF8 -ErrorAction Stop | ConvertFrom-Json } catch { $null } }
function Test-LockStale($lock) {
    if (-not $lock) { return $true }
    if ([int]$lock.pid -ne 0) { return -not (Get-Process -Id ([int]$lock.pid) -ErrorAction SilentlyContinue) }
    ((Get-Date) - [datetime]$lock.at).TotalSeconds -gt 120
}
function Get-ScreenLock {
    $deadline = (Get-Date).AddMinutes(30)
    while ($true) {
        try {
            $fs = [IO.File]::Open($lockFile, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
            $fs.Close()
            @{ repo = $repo; pid = $PID; at = (Get-Date).ToString('o') } | ConvertTo-Json | Set-Content $lockFile -Encoding UTF8
            return
        } catch [IO.IOException] {
            $lock = Read-Lock
            if (Test-LockStale $lock) { Remove-Item $lockFile -Force -ErrorAction SilentlyContinue; continue }
            if ((Get-Date) -gt $deadline) { throw "30 分待っても画面の鍵が空きません（使っている作業ツリー: $($lock.repo)）" }
            Write-Output "画面を別の作業ツリーが使っています（$($lock.repo)）。空くまで待ちます"
            Start-Sleep -Seconds 10
        }
    }
}
function Remove-ScreenLock {
    $lock = Read-Lock
    if ($lock -and $lock.repo -eq $repo -and [int]$lock.pid -eq $PID) { Remove-Item $lockFile -Force -ErrorAction SilentlyContinue }
}

# ---------- プロセス ----------
# 起動したプロセスとその子孫の PID（Electron 版は描画・GPU などを子のプロセスで動かす）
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

function Measure-Memory($rootPid) {
    $ws = 0; $priv = 0; $n = 0
    foreach ($id in (Get-Tree $rootPid)) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($p) { $ws += $p.WorkingSet64; $priv += $p.PrivateMemorySize64; $n++ }
    }
    [pscustomobject]@{ WsMB = [math]::Round($ws / 1MB, 1); PrivateMB = [math]::Round($priv / 1MB, 1); Procs = $n }
}

# ウィンドウを閉じる操作で終わらせ（gpui は閉じるときに読み込みのキャッシュなどを書く）、残ったものは止める。
# 止めるのは、起動した PID とその子孫だけ（名前では止めない）
function Stop-Tree($rootPid) {
    $ids = Get-Tree $rootPid
    $p = Get-Process -Id $rootPid -ErrorAction SilentlyContinue
    if ($p) { [void]$p.CloseMainWindow(); [void]$p.WaitForExit(10000) }
    foreach ($id in $ids) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
    foreach ($id in $ids) { Wait-Process -Id $id -Timeout 10 -ErrorAction SilentlyContinue }
}

# ---------- 準備 ----------
function Copy-Unbuffered($from, $to) {
    # /J: バッファを通さずに書く（書いたファイルを OS のキャッシュに残さない）
    robocopy $from $to /E /J /NFL /NDL /NJH /NJS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy が失敗しました（$LASTEXITCODE）: $from → $to" }
}

# 消す。アプリが終わった直後は、Defender の検査などでファイルがしばらく使用中になることがあるので、10 秒まで待ち直す
function Remove-Dir($dir) {
    for ($i = 0; (Test-Path $dir); $i++) {
        try { Remove-Item $dir -Recurse -Force -ErrorAction Stop }
        catch { if ($i -ge 20) { throw }; Start-Sleep -Milliseconds 500 }
    }
}

function New-Instance($dir, [switch]$Unbuffered) {
    Remove-Dir $dir
    $vaultCopy = Join-Path $dir 'Vault'
    $appDir = Join-Path $dir 'app'
    $appData = Join-Path $dir 'AppData'
    New-Item -ItemType Directory -Force $appData | Out-Null
    if ($Unbuffered) { Copy-Unbuffered $Vault $vaultCopy } else { robocopy $Vault $vaultCopy /E /NFL /NDL /NJH /NJS /NP | Out-Null }
    if ($App -eq 'gpui') {
        New-Item -ItemType Directory -Force $appDir | Out-Null
        if ($Unbuffered) { robocopy (Split-Path $GpuiExe) $appDir (Split-Path $GpuiExe -Leaf) /J /NFL /NDL /NJH /NJS /NP | Out-Null }
        else { Copy-Item $GpuiExe $appDir }
        $exe = Join-Path $appDir (Split-Path $GpuiExe -Leaf)
    } else {
        if ($Unbuffered) { Copy-Unbuffered $ElectronDir $appDir } else { robocopy $ElectronDir $appDir /E /NFL /NDL /NJH /NJS /NP | Out-Null }
        $exe = Join-Path $appDir 'Jade.exe'
        # Electron 版: データの置き場所をテスト用の環境変数で一時フォルダに向け、開くフォルダ（roots.json）を書く
        $userData = Join-Path $appData 'Jade'
        New-Item -ItemType Directory -Force $userData | Out-Null
        ConvertTo-Json -InputObject @(@{ name = 'Vault'; dir = $vaultCopy }) -Compress |
            Set-Content (Join-Path $userData 'roots.json') -Encoding UTF8
    }
    [pscustomobject]@{ Exe = $exe; Vault = $vaultCopy; AppData = $appData }
}

# 1 回分を測る
function Measure-Once($inst, $label) {
    # この PowerShell の中だけで変える。ユーザーの設定・下書き・キャッシュに触れない
    $env:APPDATA = $inst.AppData
    $env:LOCALAPPDATA = $inst.AppData
    $env:KM_TEST_USER_DATA = Join-Path $inst.AppData 'Jade'
    $env:KM_TEST_HIDDEN = $null

    # 測る直前の PC の混み具合（ほかの作業で CPU やメモリが埋まっていると値が狂うので、回ごとに残す）
    $load = (Get-Counter '\Processor(_Total)\% Processor Time', '\Memory\Available MBytes' -SampleInterval 1 -MaxSamples 1).CounterSamples

    # マウスを画面の右下の隅へ逃がす（行の上にあると、ホバーの色が付いて画面の変化に数えてしまう）
    $screen = [Windows.Forms.SystemInformation]::VirtualScreen
    [void][JadeBench]::SetCursorPos($screen.Right - 1, $screen.Bottom - 1)

    $sw = [Diagnostics.Stopwatch]::StartNew()
    # ShellExecute で起動して、ハンドルを受け継がせない（drive.ps1 と同じ理由）
    $p = if ($App -eq 'gpui') { Start-Process $inst.Exe -ArgumentList ('"' + $inst.Vault + '"') -PassThru } else { Start-Process $inst.Exe -PassThru }
    try {
        $list = [JadeBench]::WaitSettled($p.Id, $sw, 0, $MinChange, $SettleMs, $TimeoutMs, $treeArea, $MinInk, (Join-Path $out "$label-list.png"))
        $mem = Measure-Memory $p.Id
        # 一覧が出た直後は読み込みの後片付けの途中で、作業セットが回ごとに大きく揺れる（gpui で 310〜580 MB）。
        # 一覧が出てから 10 秒たった時点の値を、落ち着いたメモリの使用量として別に測る
        $wait = $list.LastChangeMs + 10000 - $sw.ElapsedMilliseconds
        if ($wait -gt 0) { Start-Sleep -Milliseconds $wait }
        $idle = Measure-Memory $p.Id

        # 検索欄に移ってから、変化が収まるのを待つ（フォーカスの表示の変化を検索の時間に入れない）
        $p.Refresh()
        [JadeBench]::Front($p.MainWindowHandle)
        [Windows.Forms.SendKeys]::SendWait('^+f')
        Start-Sleep -Milliseconds 1000
        $t0 = $sw.ElapsedMilliseconds
        [JadeBench]::TypeAll($Query)
        $search = [JadeBench]::WaitSettled($p.Id, $sw, $t0, $MinChange, 2000, $TimeoutMs, $null, 0, (Join-Path $out "$label-search.png"))
        $mem2 = Measure-Memory $p.Id
    } finally {
        Stop-Tree $p.Id
    }
    [pscustomobject]@{
        app = $App; label = $label
        window_ms = $list.WindowMs; list_first_ms = $list.InkMs; list_ms = $list.LastChangeMs
        ws_mb = $mem.WsMB; private_mb = $mem.PrivateMB; procs = $mem.Procs
        ws_idle_mb = $idle.WsMB; private_idle_mb = $idle.PrivateMB
        search_ms = $search.LastChangeMs - $t0
        ws_after_search_mb = $mem2.WsMB
        frame_ms = [math]::Round($list.FrameMs, 1); search_frame_ms = [math]::Round($search.FrameMs, 1)
        cpu_pct_before = [math]::Round($load[0].CookedValue, 0); avail_mb_before = [math]::Round($load[1].CookedValue, 0)
        interfered_ms = $list.InterferedMs; search_interfered_ms = $search.InterferedMs
        list_timeline = $list.Timeline; search_timeline = $search.Timeline
    }
}

# 1 回分を測り、ほかの窓に邪魔された回（通知が重なった・前から外された）は捨てて測り直す（3 回まで）。
# 捨てた回も <label>-discard<n> として結果と画像に残す。$newInst は回ごとに測る対象を用意する
function Invoke-Run($label, [scriptblock]$newInst) {
    for ($try = 1; ; $try++) {
        $r = Measure-Once (& $newInst) $label
        if ($r.interfered_ms -lt 0 -and $r.search_interfered_ms -lt 0) { return $r }
        $tag = "$label-discard$try"
        foreach ($kind in 'list', 'search') {
            $png = Join-Path $out "$label-$kind.png"
            if (Test-Path $png) { Move-Item $png (Join-Path $out "$tag-$kind.png") -Force }
        }
        $r.label = $tag
        $script:results += $r
        # Write-Output だと関数の戻り値に混ざるので、画面にだけ出す
        Write-Host ("{0}: ほかの窓に邪魔されたので捨てて測り直します（一覧 {1} ms・検索 {2} ms の時点）" -f $tag, $r.interfered_ms, $r.search_interfered_ms)
        if ($try -ge 3) { throw "$label は 3 回続けて邪魔されました" }
    }
}

# 一覧の画像を縮めて 1 枚に並べる（全部の回で一覧が出ていることを、1 枚で目で確かめるため）
function Save-ContactSheet($pngs, $path) {
    $cols = 4; $tw = 480
    $imgs = $pngs | ForEach-Object { [Drawing.Image]::FromFile($_) }
    $th = [int]($imgs[0].Height * $tw / $imgs[0].Width)
    $rows = [math]::Ceiling($imgs.Count / $cols)
    $sheet = New-Object Drawing.Bitmap ($cols * $tw), ($rows * ($th + 24))
    $g = [Drawing.Graphics]::FromImage($sheet)
    $g.Clear([Drawing.Color]::White)
    $font = New-Object Drawing.Font 'Meiryo', 10
    for ($i = 0; $i -lt $imgs.Count; $i++) {
        $x = ($i % $cols) * $tw; $y = [math]::Floor($i / $cols) * ($th + 24)
        $g.DrawString([IO.Path]::GetFileNameWithoutExtension($pngs[$i]), $font, [Drawing.Brushes]::Black, $x + 4, $y + 2)
        $g.DrawImage($imgs[$i], $x, $y + 24, $tw, $th)
    }
    $sheet.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $sheet.Dispose(); $imgs | ForEach-Object { $_.Dispose() }
}

function Get-Median($xs) {
    $s = @($xs | Sort-Object)
    if ($s.Count % 2) { $s[[int][math]::Floor($s.Count / 2)] } else { ($s[$s.Count / 2 - 1] + $s[$s.Count / 2]) / 2 }
}

# 中央値とばらつき（(最大 − 最小) / 中央値）。空回し（warmup）と捨てた回（-discard<n>）は数えない
function Write-Summary($rows) {
    foreach ($m in 'cold', 'warm') {
        $rs = @($rows | Where-Object { $_.label -match "^$m-\d+$" })
        if (-not $rs.Count) { continue }
        foreach ($k in 'list_first_ms', 'list_ms', 'ws_mb', 'ws_idle_mb', 'private_idle_mb', 'search_ms') {
            $xs = @($rs | ForEach-Object { [double]$_.$k })
            $med = Get-Median $xs
            $min = ($xs | Measure-Object -Minimum).Minimum; $max = ($xs | Measure-Object -Maximum).Maximum
            $spread = if ($med) { [math]::Round(($max - $min) / $med * 100, 1) } else { 0 }
            Write-Output ("{0} {1}: 中央値 {2} / 最小 {3} / 最大 {4} / ばらつき {5}% （{6} 回）" -f $m, $k, $med, $min, $max, $spread, $xs.Count)
        }
    }
}

# ---------- 本体 ----------
if ($Report) {
    Write-Summary (Import-Csv (Join-Path $Report 'results.tsv') -Delimiter "`t" -Encoding UTF8)
    return
}
if (-not $App) { throw '-App gpui か -App electron を付けてください' }
$exeCheck = if ($App -eq 'gpui') { $GpuiExe } else { Join-Path $ElectronDir 'Jade.exe' }
if (-not (Test-Path $exeCheck)) { throw "アプリがありません: $exeCheck" }
if (-not (Test-Path $Vault)) {
    Write-Output "テスト用の Vault を作ります: $Vault"
    Push-Location $repo
    try { cargo run --release -q -p jade-core --example gen_vault -- $Vault 20000 1 } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw 'gen_vault が失敗しました' }
}
New-Item -ItemType Directory -Force $out | Out-Null
$script:results = @()

Get-ScreenLock
try {
    if ($Mode -in 'both', 'cold') {
        for ($i = 1; $i -le $Runs; $i++) {
            # 測り直すときも、写し直してから測る（前の回でファイルを読んでいるため）
            $dir = Join-Path $work "cold-$i"
            $r = Invoke-Run "cold-$i" { New-Instance $dir -Unbuffered }
            $script:results += $r
            Write-Output ("cold-{0}: 一覧 {1} ms / 作業セット {2} MB / 検索 {3} ms" -f $i, $r.list_ms, $r.ws_mb, $r.search_ms)
            Remove-Dir (Join-Path $work "cold-$i")
        }
    }
    if ($Mode -in 'both', 'warm') {
        $inst = New-Instance (Join-Path $work 'warm')
        # 空回し: ファイルを OS のキャッシュに載せ、アプリのキャッシュ（APPDATA）も作る。値は残すが集計しない
        $script:results += Invoke-Run 'warmup' { $inst }
        for ($i = 1; $i -le $Runs; $i++) {
            $r = Invoke-Run "warm-$i" { $inst }
            $script:results += $r
            Write-Output ("warm-{0}: 一覧 {1} ms / 作業セット {2} MB / 検索 {3} ms" -f $i, $r.list_ms, $r.ws_mb, $r.search_ms)
        }
        Remove-Dir (Join-Path $work 'warm')
    }
} finally {
    Remove-ScreenLock
}

$results | Export-Csv (Join-Path $out 'results.tsv') -Delimiter "`t" -NoTypeInformation -Encoding UTF8
Save-ContactSheet @(Get-ChildItem $out -Filter '*-list.png' | Sort-Object Name | ForEach-Object FullName) (Join-Path $out 'list-sheet.png')
Save-ContactSheet @(Get-ChildItem $out -Filter '*-search.png' | Sort-Object Name | ForEach-Object FullName) (Join-Path $out 'search-sheet.png')
Write-Summary $results
Write-Output "結果: $out"
