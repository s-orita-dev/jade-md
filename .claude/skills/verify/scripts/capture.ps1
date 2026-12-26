# 書き留め窓（X1）を、画面とファイルで順に確かめる。drive launch の後に実行し、最後に drive stop する。
#   powershell -NoProfile -File .claude\skills\verify\scripts\capture.ps1
# 結果は 1 行ずつ「OK/NG 項目: 中身」で出す。画像は launch の証拠のフォルダに capture-*.png で残す。
# 画像は画面全体を撮る（書き留め窓が別のアプリの上にあることを見るため）。
# 位置と大きさを覚えることは、最後に窓を動かして隠し、drive relaunch の後に -Reopen を付けて実行して確かめる:
#   capture.ps1 → drive relaunch → capture.ps1 -Reopen
# 性能（キーを押してから窓が出るまでの時間、出したままのメモリの増え方）は、drive launch の直後に -Perf を付けて実行する:
#   capture.ps1 -Perf（書き留め窓をまだ開いていない状態で始める。最初の 1 回は窓を作る分を含む）
param([switch]$Reopen, [switch]$Perf)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class C {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
    [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
    [DllImport("user32.dll")] public static extern bool RegisterHotKey(IntPtr h, int id, uint mods, uint vk);
    [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr h, int id);
    [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint flags);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int hh, bool repaint);
    [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Explicit, Size = 40)] public struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public KEYBDINPUT ki; }
    public static void TypeChar(char c) {
        var down = new INPUT { type = 1, ki = new KEYBDINPUT { wScan = c, dwFlags = 4 } };
        var up = new INPUT { type = 1, ki = new KEYBDINPUT { wScan = c, dwFlags = 4 | 2 } };
        SendInput(2, new[] { down, up }, Marshal.SizeOf(typeof(INPUT)));
    }
    // 指定のプロセスが持つ、指定のクラス・題のトップレベルの窓を探す
    public static IntPtr FindOwned(uint pid, string cls, string title) {
        IntPtr h = IntPtr.Zero;
        while ((h = FindWindowEx(IntPtr.Zero, h, cls, title)) != IntPtr.Zero) {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid) return h;
        }
        return IntPtr.Zero;
    }
    // 本体の窓。Process.MainWindowHandle は、書き留め窓（WS_EX_TOOLWINDOW）が出ているとそちらを返すことがあるので使わない
    public static IntPtr MainOf(uint pid) {
        IntPtr h = IntPtr.Zero;
        while ((h = FindWindowEx(IntPtr.Zero, h, "Zed::Window", null)) != IntPtr.Zero) {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid && (GetWindowLong(h, -20) & 0x80) == 0) return h;
        }
        return IntPtr.Zero;
    }
}
'@
[void][C]::SetProcessDPIAware()

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..\..')).Path
$repoKey = -join ([Security.Cryptography.MD5]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($repo.ToLowerInvariant())) |
    Select-Object -First 4 | ForEach-Object { $_.ToString('x2') })
$stateFile = Join-Path $env:TEMP "jade-verify-$repoKey\state.json"
if (-not (Test-Path $stateFile)) { throw '先に drive launch してください' }
$state = Get-Content $stateFile -Raw -Encoding UTF8 | ConvertFrom-Json
$app = Get-Process -Id $state.pid
$main = [C]::MainOf([uint32]$app.Id)
if ($main -eq [IntPtr]::Zero) { throw 'ウィンドウがありません' }

function Save-Screen($name) {
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp = New-Object Drawing.Bitmap $b.Width, $b.Height
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
    $bmp.Save((Join-Path $state.evidence "capture-$name.png"), [Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}
function Send-Key($vk) { [C]::keybd_event($vk, 0, 0, [UIntPtr]::Zero); [C]::keybd_event($vk, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 300 }
function Send-Ctrl($vk) { [C]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero); Send-Key $vk; [C]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 200 }
# Ctrl+Alt+N を押して離す（RegisterHotKey は SendInput で入れたキーにも反応する）
function Send-CaptureHotkey {
    [C]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero); [C]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero)
    [C]::keybd_event(0x4E, 0, 0, [UIntPtr]::Zero); [C]::keybd_event(0x4E, 0, 2, [UIntPtr]::Zero)
    [C]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero); [C]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 800
}
function Send-Text($text) {
    foreach ($c in $text.ToCharArray()) { [C]::TypeChar($c); Start-Sleep -Milliseconds 20 }
    Start-Sleep -Milliseconds 300
}
function Send-Click($x, $y) {
    [void][C]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 200
    [C]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [C]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 400
}
function Report($ok, $item, $detail) { Write-Output ("{0} {1}: {2}" -f $(if ($ok) { 'OK' } else { 'NG' }), $item, $detail) }
# トレイのメニューを出し、上から $index 番目（1 始まり。開く・書き留める・終了）を選ぶ。
# Windows 11 ではアイコンの本当の位置が定まらないので、シェルと同じ知らせを tray-icon の隠しウィンドウへ送る（resident.ps1 と同じ）
function Use-TrayMenu($index) {
    $owner = [C]::FindOwned([uint32]$app.Id, 'tray_icon_app', [NullString]::Value)
    if ($owner -eq [IntPtr]::Zero) { throw 'トレイの持ち主の窓（tray_icon_app）が見つかりません' }
    [void][C]::PostMessage($owner, 6002, [IntPtr]1, [IntPtr]0x0205) # WM_RBUTTONUP
    Start-Sleep -Milliseconds 800
    # 矢印キーはメニューに届かないことがある（前面が別のアプリのとき）ので、メニューの窓（#32768）の項目をクリックする
    $m = [C]::FindWindowEx([IntPtr]::Zero, [IntPtr]::Zero, '#32768', [NullString]::Value)
    if ($m -eq [IntPtr]::Zero) { throw 'トレイのメニューが出ません' }
    $mr = New-Object C+RECT; [void][C]::GetWindowRect($m, [ref]$mr)
    $itemH = ($mr.B - $mr.T) / 3
    Send-Click (($mr.L + $mr.R) / 2) ([int]($mr.T + $itemH * ($index - 0.5)))
    Start-Sleep -Milliseconds 800
}
function Find-Capture { [C]::FindOwned([uint32]$app.Id, [NullString]::Value, 'Jade 書き留め') }
# 窓の真ん中の点で一番上に見えている窓が、その窓か（ほかの窓に隠れていないか）
function Test-OnTop($h) {
    $r = New-Object C+RECT; [void][C]::GetWindowRect($h, [ref]$r)
    $p = New-Object C+POINT; $p.X = [int](($r.L + $r.R) / 2); $p.Y = [int](($r.T + $r.B) / 2)
    [C]::GetAncestor([C]::WindowFromPoint($p), 2) -eq $h # GA_ROOT
}

$rectFile = Join-Path $state.evidence 'capture-rect.txt'
function Get-Rect($h) { $r = New-Object C+RECT; [void][C]::GetWindowRect($h, [ref]$r); "$($r.L),$($r.T),$($r.R),$($r.B)" }

if ($Perf) {
    # キーを押して離した直後から、書き留め窓が見えて前面になるまでを 1 ms ごとに見る（描き終わりではなく、窓が出て前面になった時点）
    function Measure-Show {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        [C]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero); [C]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero)
        [C]::keybd_event(0x4E, 0, 0, [UIntPtr]::Zero); [C]::keybd_event(0x4E, 0, 2, [UIntPtr]::Zero)
        [C]::keybd_event(0x10, 0, 2, [UIntPtr]::Zero); [C]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
        $h = [IntPtr]::Zero
        while ($sw.ElapsedMilliseconds -lt 5000) {
            if ($h -eq [IntPtr]::Zero) { $h = Find-Capture }
            if ($h -ne [IntPtr]::Zero -and [C]::IsWindowVisible($h) -and [C]::GetForegroundWindow() -eq $h) { return $sw.Elapsed.TotalMilliseconds }
            Start-Sleep -Milliseconds 1
        }
        return -1
    }
    function Mem { $app.Refresh(); '{0:N1} MB（作業セット {1:N1} MB）' -f ($app.PrivateMemorySize64 / 1MB), ($app.WorkingSet64 / 1MB) }
    [void][C]::SetForegroundWindow($main); Start-Sleep -Seconds 3
    Write-Output "MEM 開く前: $(Mem)"
    $first = Measure-Show
    Write-Output ("PERF 最初に開く（窓を作る）: {0:N1} ms" -f $first)
    Start-Sleep -Seconds 2
    Write-Output "MEM 開いた直後: $(Mem)"
    # 2 回目からは、隠した窓を出すだけ
    $warm = @()
    for ($i = 0; $i -lt 10; $i++) {
        Send-CaptureHotkey # 隠す
        [void][C]::SetForegroundWindow($main); Start-Sleep -Milliseconds 300
        $warm += Measure-Show
    }
    $s = $warm | Sort-Object
    $failed = @($warm | Where-Object { $_ -lt 0 }).Count
    Write-Output ("PERF 隠した窓を出す（10 回）: 中央値 {0:N1} ms・最小 {1:N1} ms・最大 {2:N1} ms・出なかった回 {3}" -f (($s[4] + $s[5]) / 2), $s[0], $s[9], $failed)
    Write-Output "MEM 出し入れ 10 回の後: $(Mem)"
    Start-Sleep -Seconds 60
    Write-Output "MEM 出したまま 60 秒: $(Mem)"
    # 書いて保存するのを 20 回（書くたびに新しいメモ）
    for ($i = 1; $i -le 20; $i++) { Send-Text "性能の確かめ $i"; Send-Ctrl 0x0D; Start-Sleep -Milliseconds 200 }
    Start-Sleep -Seconds 2
    $saved = @(Get-ChildItem $state.vault -Filter '性能の確かめ*.md').Count
    Write-Output "MEM 20 件を保存した後: $(Mem)（保存できたメモ $saved 件）"
    Send-CaptureHotkey
    Start-Sleep -Seconds 3
    Write-Output "MEM 隠して 3 秒後: $(Mem)"
    return
}

if ($Reopen) {
    # 起動し直した後: キーで出すと、前に隠したときと同じ位置と大きさに出る
    $want = Get-Content $rectFile -Raw
    Send-CaptureHotkey
    $ch = Find-Capture
    $got = Get-Rect $ch
    Save-Screen '9-reopened'
    Report ([C]::IsWindowVisible($ch) -and $got -eq $want.Trim()) '起動し直しても、前と同じ位置と大きさに出る' "前 $($want.Trim())・今 $got"
    Send-CaptureHotkey
    return
}

$front = $null
try {
    # 別のアプリ（capture-front）を出して前にする
    $code = 'Add-Type -A System.Windows.Forms, System.Drawing; $f = New-Object Windows.Forms.Form; $f.Text = "capture-front"; $f.Width = 900; $f.Height = 700; $f.StartPosition = "Manual"; $f.Location = New-Object Drawing.Point 40, 40; [Windows.Forms.Application]::Run($f)'
    $enc = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))
    $front = Start-Process powershell -ArgumentList @('-NoProfile', '-EncodedCommand', $enc) -PassThru
    $fh = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $fh -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 500; $fh = [C]::FindWindowEx([IntPtr]::Zero, [IntPtr]::Zero, [NullString]::Value, 'capture-front') }
    if ($fh -eq [IntPtr]::Zero) { throw 'capture-front の窓が出ません' }
    [void][C]::SetForegroundWindow($fh); Start-Sleep -Milliseconds 500

    # 1. トレイのメニューの「書き留める」で窓が出る
    Use-TrayMenu 2
    # 最初に開くときは窓と編集欄を作るので、出るまで少し待つ
    $ch = [IntPtr]::Zero
    for ($i = 0; $i -lt 20 -and -not ($ch -ne [IntPtr]::Zero -and [C]::IsWindowVisible($ch)); $i++) { Start-Sleep -Milliseconds 250; $ch = Find-Capture }
    Report ($ch -ne [IntPtr]::Zero -and [C]::IsWindowVisible($ch)) 'メニューの「書き留める」で窓が出る' "窓 $ch"
    if ($ch -eq [IntPtr]::Zero) { throw '書き留め窓が見つかりません' }
    Report ([C]::GetForegroundWindow() -eq $ch) '出た窓が前面' "前面は書き留め窓: $([C]::GetForegroundWindow() -eq $ch)"
    $ex = [C]::GetWindowLong($ch, -20) # GWL_EXSTYLE
    Report (($ex -band 0x8) -ne 0) '最前面（WS_EX_TOPMOST）' ('EXSTYLE 0x{0:X}' -f $ex)
    Report (($ex -band 0x80) -ne 0 -and ($ex -band 0x40000) -eq 0) 'タスクバーに出ない（TOOLWINDOW・APPWINDOW なし）' ('EXSTYLE 0x{0:X}' -f $ex)

    # 2. 別のアプリを書き留め窓に重ね、クリックして前にしても、書き留め窓が上に見える
    $r = New-Object C+RECT; [void][C]::GetWindowRect($ch, [ref]$r)
    [void][C]::MoveWindow($fh, $r.L - 100, $r.T - 100, ($r.R - $r.L) + 200, ($r.B - $r.T) + 200, $true)
    Start-Sleep -Milliseconds 300
    Send-Click ($r.L - 50) ($r.T - 50) # 書き留め窓の外の capture-front をクリック
    Save-Screen '1-front-clicked'
    Report ([C]::GetForegroundWindow() -eq $fh) '別のアプリが前面' "前面は capture-front: $([C]::GetForegroundWindow() -eq $fh)"
    Report (Test-OnTop $ch) '別のアプリが前面でも、書き留め窓が上に見える' "真ん中の点の窓が書き留め窓: $(Test-OnTop $ch)"

    # 3. 書き留め窓をクリックして文字を入れる
    Send-Click (($r.L + $r.R) / 2) (($r.T + $r.B) / 2)
    Send-Text '書き留めの確かめ'
    Save-Screen '2-typed'
    Report ([C]::GetForegroundWindow() -eq $ch) '書き留め窓に文字を入れる（画像 capture-2-typed で文字を見る）' "前面は書き留め窓: $([C]::GetForegroundWindow() -eq $ch)"

    # 4. 2 行目を書き、Ctrl+Enter で保存する。1 行目の名前のメモが Vault の一番上のフォルダにでき、窓は空に戻る
    $vault = $state.vault
    $before = @(Get-ChildItem $vault -Filter *.md).Count
    Send-Key 0x0D # Enter
    Send-Text '二行目の本文'
    Send-Ctrl 0x0D
    Start-Sleep -Milliseconds 500
    Save-Screen '3-saved'
    $f1 = Join-Path $vault '書き留めの確かめ.md'
    $body = if (Test-Path $f1) { [IO.File]::ReadAllText($f1) } else { '' }
    Report ($body -eq "書き留めの確かめ`n二行目の本文") 'Ctrl+Enter で、1 行目の名前のメモを一番上のフォルダに保存する' "中身 [$($body -replace "`n", '\n')]"
    Report ([C]::IsWindowVisible($ch)) '保存した後も窓は出たまま（画像 capture-3-saved で、空の欄と保存の知らせを見る）' "見えている $([C]::IsWindowVisible($ch))"

    # 5. 続けて書くと、別の新しいメモになる
    Send-Text '二つ目の書き留め'
    Send-Ctrl 0x0D
    Start-Sleep -Milliseconds 500
    $f2 = Join-Path $vault '二つ目の書き留め.md'
    Report ((Test-Path $f2) -and [IO.File]::ReadAllText($f1) -eq "書き留めの確かめ`n二行目の本文") '書くたびに新しいメモになる（前のメモは変わらない）' "二つ目 $(Test-Path $f2)"

    # 6. 空のまま Ctrl+Enter を押しても、ファイルは増えない
    Send-Ctrl 0x0D
    Start-Sleep -Milliseconds 500
    $after = @(Get-ChildItem $vault -Filter *.md).Count
    Save-Screen '4-empty'
    Report ($after -eq $before + 2) '空では保存しない（画像 capture-4-empty で知らせを見る）' "md の数 $before → $after"

    # 7. Esc で隠れ、書きかけは残る。メニューでまた出すと続きから書ける
    Send-Text '書きかけ'
    Send-Key 0x1B # Esc
    Report (-not [C]::IsWindowVisible($ch)) 'Esc で隠れる' "見えている $([C]::IsWindowVisible($ch))"
    Use-TrayMenu 2
    Save-Screen '5-reshown'
    Report ([C]::IsWindowVisible($ch) -and [C]::GetForegroundWindow() -eq $ch) 'メニューでまた出る（画像 capture-5-reshown で「書きかけ」が残るのを見る）' "見えている $([C]::IsWindowVisible($ch))・前面 $([C]::GetForegroundWindow() -eq $ch)"
    Report (-not (Test-Path (Join-Path $vault '書きかけ.md'))) '隠しても保存はしない' "書きかけ.md $(Test-Path (Join-Path $vault '書きかけ.md'))"

    # 8. 保存したメモが本体の一覧に出る（フォルダの監視で読み直す）
    [void][C]::SetForegroundWindow($main); Start-Sleep -Milliseconds 1500
    Send-Text '書き留め'
    Start-Sleep -Milliseconds 800
    Save-Screen '6-main-list'
    Report ([C]::GetForegroundWindow() -eq $main) '本体の検索で、保存したメモが一覧に出る（画像 capture-6-main-list で 2 件を見る）' "前面は本体: $([C]::GetForegroundWindow() -eq $main)"

    # 9. 書き留め窓のキー（Ctrl+Alt+N。先に設定で選んでおく）: 本体を × で隠し、別のアプリを前にしても、キーで書き留め窓が出る。前面ならもう一度で隠れる
    [void][C]::PostMessage($main, 0x0010, [IntPtr]0, [IntPtr]0) # WM_CLOSE（× と同じ道。トレイに隠れる）
    Start-Sleep -Milliseconds 800
    Report (-not [C]::IsWindowVisible($main)) '本体を × で隠す' "本体が見えている $([C]::IsWindowVisible($main))"
    Send-Key 0x1B # 書き留め窓が前なら Esc で隠す（本体を隠すと書き留め窓が前に来る）
    [void][C]::SetForegroundWindow($fh); Start-Sleep -Milliseconds 300
    Send-CaptureHotkey
    Save-Screen '7-hotkey'
    Report ([C]::IsWindowVisible($ch) -and [C]::GetForegroundWindow() -eq $ch -and -not [C]::IsWindowVisible($main)) '本体が隠れていても、キーで書き留め窓が前に出る' "書き留め窓 見えている $([C]::IsWindowVisible($ch))・前面 $([C]::GetForegroundWindow() -eq $ch)・本体 $([C]::IsWindowVisible($main))"
    Send-CaptureHotkey
    Report (-not [C]::IsWindowVisible($ch)) '前面のときにキーを押すと隠れる' "見えている $([C]::IsWindowVisible($ch))"
    Send-CaptureHotkey
    Report ([C]::IsWindowVisible($ch) -and [C]::GetForegroundWindow() -eq $ch) 'もう一度押すとまた出る' "見えている $([C]::IsWindowVisible($ch))・前面 $([C]::GetForegroundWindow() -eq $ch)"
    Send-Key 0x1B
    Use-TrayMenu 1 # 本体を戻す（この後の確認のため）

    # 10. 書き留め窓を動かして大きさを変え、キーで隠す。位置と大きさを capture-window.json に覚え、また出すと同じ所に出る
    Send-CaptureHotkey
    [void][C]::MoveWindow($ch, 300, 200, 700, 450, $true)
    Start-Sleep -Milliseconds 500
    $moved = Get-Rect $ch
    Send-CaptureHotkey
    $json = Join-Path $state.appData 'jade-gpui\capture-window.json'
    Report ((Test-Path $json) -and -not [C]::IsWindowVisible($ch)) '隠すと位置と大きさを覚える' "$(if (Test-Path $json) { Get-Content $json -Raw } else { 'ファイルが無い' })"
    Send-CaptureHotkey
    Report ((Get-Rect $ch) -eq $moved) 'また出すと同じ所に出る' "動かした $moved・出した $(Get-Rect $ch)"
    Send-CaptureHotkey
    Set-Content $rectFile $moved

    # 11. 編集欄の上書き保存のキー（Ctrl+Shift+S）も、書き留め窓では同じ保存になる（一番上のフォルダに 1 行目の名前で書き、空に戻る）
    # ほかのアプリが Ctrl+Shift+S を PC 全体のキーとして取っていると、キーが窓に届かないので確かめない（SKIP）
    $free = [C]::RegisterHotKey([IntPtr]::Zero, 7777, 0x6, 0x53)
    if ($free) { [void][C]::UnregisterHotKey([IntPtr]::Zero, 7777) }
    if (-not $free) {
        Write-Output 'SKIP Ctrl+Shift+S でも一番上のフォルダに保存する: ほかのアプリが Ctrl+Shift+S を PC 全体で使っている'
    } else {
    Send-CaptureHotkey
    # 7 で残した「書きかけ」を消してから書く
    [C]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero); Send-Key 0x41; [C]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero); Send-Key 0x2E
    Send-Text 'シフト保存の確かめ'
    [C]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero); [C]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero)
    Send-Key 0x53
    [C]::keybd_event(0x10, 0, 2, [UIntPtr]::Zero); [C]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
    Save-Screen '8-shift-save'
    $f3 = Join-Path $vault 'シフト保存の確かめ.md'
    Report ((Test-Path $f3) -and [IO.File]::ReadAllText($f3) -eq 'シフト保存の確かめ') 'Ctrl+Shift+S でも一番上のフォルダに保存する（画像 capture-8-shift-save で空に戻るのを見る）' "シフト保存の確かめ.md $(Test-Path $f3)"
    Send-CaptureHotkey
    }
} finally {
    if ($front -and -not $front.HasExited) { Stop-Process -Id $front.Id -Force }
}
