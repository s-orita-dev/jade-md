# 常駐・トレイ・呼び出しキー（S7）を、画面で順に確かめる。drive launch の後に実行し、最後に drive stop する。
#   powershell -NoProfile -File .claude\skills\verify\scripts\resident.ps1
# 結果は 1 行ずつ「OK/NG 項目: 中身」で出す。画像は launch の証拠のフォルダに resident-*.png で残す。
# 最後にトレイのメニューの「終了」を選ぶので、アプリは終わる（drive stop は一時フォルダの片付けに使う）。
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class R {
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
    // 指定のプロセスが持つ、指定のクラスのトップレベルの窓を探す
    public static IntPtr FindOwned(uint pid, string cls) {
        IntPtr h = IntPtr.Zero;
        while ((h = FindWindowEx(IntPtr.Zero, h, cls, null)) != IntPtr.Zero) {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid) return h;
        }
        return IntPtr.Zero;
    }
    [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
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
[void][R]::SetProcessDPIAware()

# drive.ps1 と同じ場所の state.json を読む
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..\..')).Path
$repoKey = -join ([Security.Cryptography.MD5]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($repo.ToLowerInvariant())) |
    Select-Object -First 4 | ForEach-Object { $_.ToString('x2') })
$stateFile = Join-Path $env:TEMP "jade-verify-$repoKey\state.json"
if (-not (Test-Path $stateFile)) { throw '先に drive launch してください' }
$state = Get-Content $stateFile -Raw -Encoding UTF8 | ConvertFrom-Json
$app = Get-Process -Id $state.pid
$h = [R]::MainOf([uint32]$app.Id)
if ($h -eq [IntPtr]::Zero) { throw 'ウィンドウがありません' }

function Save-Screen($name) {
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp = New-Object Drawing.Bitmap $b.Width, $b.Height
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
    $bmp.Save((Join-Path $state.evidence "resident-$name.png"), [Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}
function Send-Hotkey {
    # Ctrl+Shift+Space を押して離す（RegisterHotKey は SendInput で入れたキーにも反応する）
    [R]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero); [R]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero)
    [R]::keybd_event(0x20, 0, 0, [UIntPtr]::Zero); [R]::keybd_event(0x20, 0, 2, [UIntPtr]::Zero)
    [R]::keybd_event(0x10, 0, 2, [UIntPtr]::Zero); [R]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 800
}
function Send-Key($vk) { [R]::keybd_event($vk, 0, 0, [UIntPtr]::Zero); [R]::keybd_event($vk, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 300 }
function Send-Click($x, $y) {
    [void][R]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 200
    [R]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [R]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 400
}
function Report($ok, $item, $detail) { Write-Output ("{0} {1}: {2}" -f $(if ($ok) { 'OK' } else { 'NG' }), $item, $detail) }
function State { "見えている $([R]::IsWindowVisible($h))・前面 $([R]::GetForegroundWindow() -eq $h)" }
function Shown { [R]::IsWindowVisible($h) -and [R]::GetForegroundWindow() -eq $h }
# 別のアプリ（resident-front）を、ユーザーと同じくタイトルバーのクリックで前に出す
function Focus-Front {
    $fr = New-Object R+RECT; [void][R]::GetWindowRect($fh, [ref]$fr)
    Send-Click ($fr.L + 120) ($fr.T + 15)
}
# トレイのアイコンへのマウスの知らせを、アイコンの持ち主（tray-icon の隠しウィンドウ）へ送る。
# Windows 11 では新しいアイコンは「隠れているインジケーター」（^）に入り、本当にクリックする位置が定まらないため
# （spikes/tray-hotkey/README.md）。tray-icon の知らせは WM_USER_TRAYICON = 6002、wParam はアイコンの ID
function Send-TrayMouse($mouseMsg) {
    $owner = [R]::FindOwned([uint32]$app.Id, 'tray_icon_app')
    if ($owner -eq [IntPtr]::Zero) { throw 'トレイの持ち主の窓（tray_icon_app）が見つかりません' }
    [void][R]::PostMessage($owner, 6002, [IntPtr]1, [IntPtr]$mouseMsg)
    Start-Sleep -Milliseconds 800
}
# トレイのメニューを出し、上から $index 番目（1 始まり。開く・書き留める・終了）を選ぶ
function Use-TrayMenu($index) {
    Send-TrayMouse 0x0205 # WM_RBUTTONUP
    Save-Screen "menu-$index"
    for ($i = 0; $i -lt $index; $i++) { Send-Key 0x28 } # ↓
    Send-Key 0x0D # Enter
    Start-Sleep -Milliseconds 800
}
function Memory($label) {
    $app.Refresh()
    Write-Output ("MEM {0}: 作業セット {1:N1} MB・プライベート {2:N1} MB" -f $label, ($app.WorkingSet64 / 1MB), ($app.PrivateMemorySize64 / 1MB))
}

$front = $null
try {
    [void][R]::SetForegroundWindow($h); Start-Sleep -Milliseconds 500
    Save-Screen '1-open'
    Memory '表示中'

    # 1. × を本当にクリックする
    $r = New-Object R+RECT; [void][R]::GetWindowRect($h, [ref]$r)
    Send-Click ($r.R - 22) ($r.T + 16)
    Start-Sleep -Milliseconds 800
    $app.Refresh()
    Save-Screen '2-closed'
    Report ((-not $app.HasExited) -and -not [R]::IsWindowVisible($h)) '× で隠れてプロセスは残る' "終わった $($app.HasExited)・$(State)"
    Start-Sleep -Seconds 3
    Memory 'トレイに常駐中（隠して 3 秒後）'

    # 2. 別のアプリを前にして、呼び出しのキーで出す
    $code = 'Add-Type -A System.Windows.Forms, System.Drawing; $f = New-Object Windows.Forms.Form; $f.Text = "resident-front"; $f.Width = 600; $f.Height = 400; $f.StartPosition = "Manual"; $f.Location = New-Object Drawing.Point 40, 40; [Windows.Forms.Application]::Run($f)'
    $enc = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))
    $front = Start-Process powershell -ArgumentList @('-NoProfile', '-EncodedCommand', $enc) -PassThru
    $fh = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $fh -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 500; $fh = [R]::FindWindowEx([IntPtr]::Zero, [IntPtr]::Zero, [NullString]::Value, 'resident-front') }
    if ($fh -eq [IntPtr]::Zero) { throw 'resident-front の窓が出ません' }
    Focus-Front
    Report ([R]::GetForegroundWindow() -eq $fh) '別のアプリが前' "前面は resident-front: $([R]::GetForegroundWindow() -eq $fh)"
    Send-Hotkey
    Save-Screen '3-hotkey-show'
    Report (Shown) '呼び出しのキーで、隠した窓が前に出る' (State)

    # 前面のときに押すと隠れ、もう一度で出る（Electron 版の toggleWindow と同じ）
    Send-Hotkey
    Report (-not [R]::IsWindowVisible($h)) '呼び出しのキーで隠れる' (State)
    Send-Hotkey
    Report (Shown) '呼び出しのキーでまた出る' (State)

    # 見えているが、別のアプリの後ろにあるとき: 押すと前に出る（隠れない）
    Focus-Front
    Send-Hotkey
    Report (Shown) '後ろにある窓が、呼び出しのキーで前に出る' (State)

    # 3. アイコンの左クリック: 前面なら隠れ、もう一度で出る
    Send-TrayMouse 0x0202 # WM_LBUTTONUP
    Report (-not [R]::IsWindowVisible($h)) 'アイコンの左クリックで隠れる' (State)
    Send-TrayMouse 0x0202
    Report (Shown) 'アイコンの左クリックで出る' (State)

    # 4. トレイのメニューの「開く」: × で隠し、別のアプリを前にしてから選ぶ
    [void][R]::PostMessage($h, 0x0010, [IntPtr]0, [IntPtr]0) # WM_CLOSE（× と同じ道を通る。× のクリックは 1 で確かめた）
    Start-Sleep -Milliseconds 600
    Focus-Front
    Use-TrayMenu 1
    Save-Screen '4-menu-open'
    Report (Shown) 'メニューの「開く」' (State)

    # 5. トレイのメニューの「終了」
    Use-TrayMenu 3
    $exited = $app.WaitForExit(5000)
    Save-Screen '5-quit'
    Report $exited 'メニューの「終了」でプロセスが終わる' "終わった $exited"
} finally {
    if ($front -and -not $front.HasExited) { Stop-Process -Id $front.Id -Force }
}
