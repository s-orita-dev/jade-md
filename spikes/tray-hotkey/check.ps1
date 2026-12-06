# tray-hotkey の 1 つの案を、画面で順に確かめる（使い捨て）。
#   .\check.ps1 -Exe <tray-hotkey.exe> -Mode crates|win32 -Out <証拠のフォルダ>
# 画面の鍵（%TEMP%\jade-verify-screen.lock、形式は .claude/skills/verify/scripts/drive.ps1 と同じ）を取ってから画面を使い、終わったら返す。
# 結果は 1 行ずつ「OK/NG 項目: 中身」で出す。アプリの側の記録は %TEMP%\tray-hotkey-spike.log。
param(
    [Parameter(Mandatory)] [string]$Exe,
    [Parameter(Mandatory)] [ValidateSet('crates', 'win32')] [string]$Mode,
    [Parameter(Mandatory)] [string]$Out
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class W {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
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
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    // 指定のプロセスが持つ、指定のクラスのトップレベルの窓を探す
    public static IntPtr FindOwned(uint pid, string cls) {
        IntPtr h = IntPtr.Zero;
        while ((h = FindWindowEx(IntPtr.Zero, h, cls, null)) != IntPtr.Zero) {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid) return h;
        }
        return IntPtr.Zero;
    }
}
'@
[void][W]::SetProcessDPIAware()

$lockFile = Join-Path $env:TEMP 'jade-verify-screen.lock'
$repo = (Resolve-Path "$PSScriptRoot\..\..").Path
function Write-Lock($procId) { @{ repo = $repo; pid = $procId; at = (Get-Date).ToString('o') } | ConvertTo-Json | Set-Content $lockFile -Encoding UTF8 }
function Get-Lock {
    $deadline = (Get-Date).AddMinutes(30)
    while ($true) {
        try { $fs = [IO.File]::Open($lockFile, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write); $fs.Close(); Write-Lock 0; return }
        catch [IO.IOException] {
            $l = try { Get-Content $lockFile -Raw -Encoding UTF8 | ConvertFrom-Json } catch { $null }
            $stale = (-not $l) -or (([int]$l.pid -ne 0) -and -not (Get-Process -Id ([int]$l.pid) -ErrorAction SilentlyContinue)) -or (([int]$l.pid -eq 0) -and ((Get-Date) - [datetime]$l.at).TotalSeconds -gt 120)
            if ($stale) { Remove-Item $lockFile -Force -ErrorAction SilentlyContinue; continue }
            if ((Get-Date) -gt $deadline) { throw "30 分待っても画面の鍵が空きません（$($l.repo)）" }
            Write-Output "画面を $($l.repo) が使っています。待ちます"
            Start-Sleep -Seconds 10
        }
    }
}
function Remove-Lock { $l = try { Get-Content $lockFile -Raw -Encoding UTF8 | ConvertFrom-Json } catch { $null }; if ($l -and $l.repo -eq $repo) { Remove-Item $lockFile -Force } }

function Save-Screen($name) {
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp = New-Object Drawing.Bitmap $b.Width, $b.Height
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
    $bmp.Save((Join-Path $Out "$Mode-$name.png"), [Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}
function Send-Hotkey {
    # Ctrl+Shift+Space を押して離す（RegisterHotKey は SendInput で入れたキーにも反応する）
    [W]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero); [W]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero)
    [W]::keybd_event(0x20, 0, 0, [UIntPtr]::Zero); [W]::keybd_event(0x20, 0, 2, [UIntPtr]::Zero)
    [W]::keybd_event(0x10, 0, 2, [UIntPtr]::Zero); [W]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 800
}
function Send-Key($vk) { [W]::keybd_event($vk, 0, 0, [UIntPtr]::Zero); [W]::keybd_event($vk, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 300 }
function Send-Click($x, $y) {
    [void][W]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 200
    [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 400
}
# 別のアプリ（spike-front）を、ユーザーと同じくタイトルバーのクリックで前に出す
function Focus-Front {
    $fr = New-Object W+RECT; [void][W]::GetWindowRect($fh, [ref]$fr)
    Send-Click ($fr.L + 120) ($fr.T + 15)
}
function Report($ok, $item, $detail) { Write-Output ("{0} {1}: {2}" -f $(if ($ok) { 'OK' } else { 'NG' }), $item, $detail) }
function State($h) { "見えている $([W]::IsWindowVisible($h))・前面 $([W]::GetForegroundWindow() -eq $h)" }

# トレイのメニューを出し、上から $index 番目（1 始まり）を選ぶ。
# Windows 11 では新しいアイコンは「隠れているインジケーター」に入り、クリックする位置が定まらないので、
# シェルが送るのと同じ「右ボタンを離した」の知らせを、アイコンの持ち主の隠しウィンドウへ送る（メニューはマウスの位置に出る）
function Use-TrayMenu($index) {
    $cls = if ($Mode -eq 'win32') { 'JadeTrayHotkeySpike' } else { 'tray_icon_app' }
    $owner = [W]::FindOwned([uint32]$app.Id, $cls)
    if ($owner -eq [IntPtr]::Zero) { throw "トレイの持ち主の窓（$cls）が見つかりません" }
    # 案 A の tray-icon は WM_USER_TRAYICON = 6002、案 B は WM_APP + 1。wParam はアイコンの ID、lParam がマウスの知らせ
    $msg = if ($Mode -eq 'win32') { 0x8001 } else { 6002 }
    [void][W]::PostMessage($owner, $msg, [IntPtr]1, [IntPtr]0x0205) # WM_RBUTTONUP
    Start-Sleep -Milliseconds 600
    Save-Screen "menu-$index"
    for ($i = 0; $i -lt $index; $i++) { Send-Key 0x28 } # ↓
    Send-Key 0x0D # Enter
    Start-Sleep -Milliseconds 800
}

New-Item -ItemType Directory -Force $Out | Out-Null
$log = Join-Path $env:TEMP 'tray-hotkey-spike.log'
Remove-Item $log -ErrorAction SilentlyContinue
Get-Lock
$front = $null
try {
    $app = Start-Process $Exe -ArgumentList $Mode -PassThru
    Write-Lock $app.Id
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 500
        $app.Refresh()
        if ($app.MainWindowHandle -ne [IntPtr]::Zero) { break }
    }
    Start-Sleep -Seconds 1
    $h = $app.MainWindowHandle
    if ($h -eq [IntPtr]::Zero) { throw '窓が出ません' }
    Save-Screen '1-open'
    Report ([W]::IsWindowVisible($h)) '起動' (State $h)

    # 1. × で閉じる: タイトルバーの × を本当にクリックする
    $r = New-Object W+RECT; [void][W]::GetWindowRect($h, [ref]$r)
    [void][W]::SetForegroundWindow($h); Start-Sleep -Milliseconds 300
    [void][W]::SetCursorPos($r.R - 22, $r.T + 16); Start-Sleep -Milliseconds 300
    [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 800
    $app.Refresh()
    Save-Screen '2-closed'
    Report ((-not $app.HasExited) -and -not [W]::IsWindowVisible($h)) '× で隠れてプロセスは残る' "終わった $($app.HasExited)・$(State $h)"

    # トレイのアイコン: Windows 11 では新しいアイコンは「隠れているインジケーター」（^）に入る。
    # アプリが記録したアイコンの位置（Shell_NotifyIconGetRect。隠れているときは ^ の位置になる）をクリックして一覧を開き、撮る
    $m = Select-String -Path $log -Pattern 'アイコンの位置 (\d+),(\d+) 大きさ (\d+)x(\d+)' -Encoding UTF8 | Select-Object -First 1
    if ($m) {
        $g = $m.Matches[0].Groups
        Send-Click ([int]$g[1].Value + [int]$g[3].Value / 2) ([int]$g[2].Value + [int]$g[4].Value / 2)
        Start-Sleep -Milliseconds 800
        Save-Screen '2b-tray'
        Send-Key 0x1B # Esc
    }

    # 2. 別のアプリを前にして、ホットキーで出す。別のアプリは、spike の窓と重ならない左上に出し、題名で探す
    $code = 'Add-Type -A System.Windows.Forms, System.Drawing; $f = New-Object Windows.Forms.Form; $f.Text = "spike-front"; $f.Width = 600; $f.Height = 400; $f.StartPosition = "Manual"; $f.Location = New-Object Drawing.Point 40, 40; [Windows.Forms.Application]::Run($f)'
    $enc = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))
    $front = Start-Process powershell -ArgumentList @('-NoProfile', '-EncodedCommand', $enc) -PassThru
    $fh = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $fh -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 500; $fh = [W]::FindWindowEx([IntPtr]::Zero, [IntPtr]::Zero, [NullString]::Value, 'spike-front') }
    if ($fh -eq [IntPtr]::Zero) { throw 'spike-front の窓が出ません' }
    Focus-Front
    Report ([W]::GetForegroundWindow() -eq $fh) '別のアプリが前' "前面は spike-front: $([W]::GetForegroundWindow() -eq $fh)"
    Send-Hotkey
    Save-Screen '3-hotkey-show'
    Report ([W]::IsWindowVisible($h) -and [W]::GetForegroundWindow() -eq $h) 'ホットキーで隠した窓が前に出る' (State $h)

    # 前面のときにもう一度押すと隠れ、もう一度で出る（Electron 版の toggleWindow と同じ）
    Send-Hotkey
    Report (-not [W]::IsWindowVisible($h)) 'ホットキーで隠れる' (State $h)
    Send-Hotkey
    Report ([W]::IsWindowVisible($h) -and [W]::GetForegroundWindow() -eq $h) 'ホットキーでまた出る' (State $h)

    # 見えているが、別のアプリの後ろにあるとき: 押すと前に出る（隠れない）
    Focus-Front
    Report ([W]::GetForegroundWindow() -eq $fh) '別のアプリが前（2 回目）' "前面は spike-front: $([W]::GetForegroundWindow() -eq $fh)"
    Send-Hotkey
    Report ([W]::IsWindowVisible($h) -and [W]::GetForegroundWindow() -eq $h) '後ろにある窓がホットキーで前に出る' (State $h)

    # 3. トレイのメニューの「開く」: × で隠し、別のアプリを前にしてから選ぶ
    [void][W]::PostMessage($h, 0x0010, [IntPtr]0, [IntPtr]0) # WM_CLOSE（× と同じ道を通る。× のクリックは 1 で確かめた）
    Start-Sleep -Milliseconds 600
    Focus-Front
    Use-TrayMenu 1
    Save-Screen '4-menu-open'
    Report ([W]::IsWindowVisible($h) -and [W]::GetForegroundWindow() -eq $h) 'メニューの「開く」' (State $h)
    # 隠して出し直した後も、入力欄にキーが届くか（IME の入力先になる前提）。結果は画像の「内容:」の行で見る
    [Windows.Forms.SendKeys]::SendWait('after-reshow')
    Start-Sleep -Milliseconds 600
    Save-Screen '4b-typed'

    # 4. トレイのメニューの「終了」
    Use-TrayMenu 2
    $exited = $app.WaitForExit(5000)
    Save-Screen '5-quit'
    Report $exited 'メニューの「終了」でプロセスが終わる' "終わった $exited"
} finally {
    if ($front -and -not $front.HasExited) { Stop-Process -Id $front.Id -Force }
    if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id -Force }
    Remove-Lock
    if (Test-Path $log) { Copy-Item $log (Join-Path $Out "$Mode-app.log") }
}
