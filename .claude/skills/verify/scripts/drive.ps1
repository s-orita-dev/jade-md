# jade-gpui を画面で確かめるための道具（computer-use が無くても使える）。
#   launch  … 実 Vault のコピーと、空の APPDATA を一時フォルダに作り、release 版を起動する
#   relaunch … ウィンドウを閉じる操作（× と同じ）で終わらせ、同じ Vault のコピーと APPDATA で起動し直す
#              （トレイに常駐して残ったときは、閉じる処理の後に PID を止める）
#   doctor  … 起動したプロセスが生きていて、ウィンドウがあるかを確かめる（何も変えない）
#   shot    … ウィンドウの画像を、証拠のフォルダに PNG で残す
#   keys    … SendKeys の書き方でキーを送る（例: "^n"・"^s"・"{ENTER}"）
#   text    … 文字をそのまま送る（SendInput の Unicode。IME の変換は通らない）
#   click   … ウィンドウの左上からの位置（物理ピクセル）をクリックする
#   run     … 手順のファイルを 1 行ずつ実行する（keys・text・scan <16 進のスキャンコード> …（IME を通る）・click <x> <y> [修飾キー]・rclick・cdclick（ダブルクリック）・drag <x1> <y1> <x2> <y2> [修飾キー]・
#             wheel <x> <y> <目盛り> [修飾キー]・move <x> <y>・clipimage <PNG>・cliptext <文字>・shot <名前>・wait <ミリ秒>）。
#             1 手ごとに PowerShell を起こすと遅いので、まとめて送るときに使う
#   stop    … launch で起動したプロセスだけを止め、一時フォルダを消す（証拠は残す）
#
# 状態は %TEMP%\jade-verify-<リポジトリの場所の短い名前>\state.json に持つ（作業ツリーごとに分かれる）。
# 証拠は <リポジトリ>\.audit\verify\<時刻>\ に残す（git には入れない）。
#
# 画面とキーボードは 1 組しかないので、別の作業ツリーの会話と同時には動かせない。launch は画面の鍵
# （%TEMP%\jade-verify-screen.lock）を取れるまで待ち（30 分まで）、stop で返す。
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateSet('launch', 'relaunch', 'doctor', 'shot', 'keys', 'text', 'click', 'run', 'stop')]
    [string]$Command,
    [Parameter(Position = 1)]
    [string]$Arg = '',
    [int]$X = 0,
    [int]$Y = 0,
    [string]$Vault = "$env:USERPROFILE\Documents\Vault",
    # フォルダを渡さずに起動する（APPDATA も空なので、開くフォルダが無い状態になる。ようこそ画面の確認用）
    [switch]$NoVault,
    # 起動の前に APPDATA の jade-gpui\ui-state.json として置くファイル（テーマ・形・窓の大きさを決めて起動する。tools/visual が使う）
    [string]$UiState = '',
    # 起動する exe（既定は target\release\jade-gpui.exe）。更新の入れ替えを、一時の場所に写した exe で確かめるときに使う
    [string]$ExePath = '',
    # ユーザーに試してもらう窓として起動する。この窓には run・keys・text・click が入力を送らず、理由を出して止まる（stop で外れる）。
    #   2026-12-02、自分の launch が失敗したのに run を続けて、ユーザーの試しの窓にキーを入れた（tools\test-drive-hold.ps1）
    [switch]$Hold
)
$ErrorActionPreference = 'Stop'
# run の mdown の後に手が失敗しても、左ボタンを押したまま残さない仕組み
. (Join-Path $PSScriptRoot 'held-button.ps1')
# 画面の鍵が古いか（ほかの作業ツリーへ渡してよいか）の判断
. (Join-Path $PSScriptRoot 'screen-lock.ps1')
# 押す位置が窓の四角の中か（位置で押す手の前に確かめる）
. (Join-Path $PSScriptRoot 'point-guard.ps1')

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..\..')).Path
# 作業ツリーごとに分ける（同じ PC で複数の作業ツリーが確かめても、Vault のコピーや APPDATA が混ざらない）
$repoKey = -join ([Security.Cryptography.MD5]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($repo.ToLowerInvariant())) |
    Select-Object -First 4 | ForEach-Object { $_.ToString('x2') })
$work = Join-Path $env:TEMP "jade-verify-$repoKey"
$stateFile = Join-Path $work 'state.json'
$lockFile = Join-Path $env:TEMP 'jade-verify-screen.lock'

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class JadeWin {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    // 今のマウスのポインターの形（cursor の手）。hCursor を、OS の標準のポインターと比べて名前にする
    [StructLayout(LayoutKind.Sequential)] public struct CURSORINFO { public int cbSize; public int flags; public IntPtr hCursor; public POINT pt; }
    [DllImport("user32.dll")] public static extern bool GetCursorInfo(ref CURSORINFO ci);
    [DllImport("user32.dll")] public static extern IntPtr LoadCursor(IntPtr inst, IntPtr name);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
    [DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    // INPUT の共用体は MOUSEINPUT が一番大きいので、その大きさに合わせる
    [StructLayout(LayoutKind.Explicit, Size = 40)] public struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public KEYBDINPUT ki; }
    public static void TypeChar(char c) {
        var down = new INPUT { type = 1, ki = new KEYBDINPUT { wScan = c, dwFlags = 4 } };
        var up = new INPUT { type = 1, ki = new KEYBDINPUT { wScan = c, dwFlags = 4 | 2 } };
        SendInput(2, new[] { down, up }, Marshal.SizeOf(typeof(INPUT)));
    }
    // スキャンコードで押して離す（実際のキーボードと同じに、仮想キーは OS が配列から決める）
    public static void PressScan(ushort scan) {
        var down = new INPUT { type = 1, ki = new KEYBDINPUT { wScan = scan, dwFlags = 8 } };
        var up = new INPUT { type = 1, ki = new KEYBDINPUT { wScan = scan, dwFlags = 8 | 2 } };
        SendInput(2, new[] { down, up }, Marshal.SizeOf(typeof(INPUT)));
    }
    [StructLayout(LayoutKind.Sequential)] public struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
    [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LASTINPUTINFO i);
    // 最後に入力（キー・マウス。この道具が送った分も含む）があった時刻（起動からのミリ秒）
    public static uint LastInputTick() { var i = new LASTINPUTINFO(); i.cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO)); GetLastInputInfo(ref i); return i.dwTime; }
    public static uint IdleMs() { return unchecked((uint)Environment.TickCount - LastInputTick()); }
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
    // 本体の窓（隠れていても返す）。Process.MainWindowHandle は、書き留め窓（WS_EX_TOOLWINDOW）が出ているとそちらを返すことがあるので使わない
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
# 画面の位置を物理ピクセルでそろえる（拡大率が 100% でない PC でも、撮った画像とクリックの位置を合わせる）
[void][JadeWin]::SetProcessDPIAware()

function Read-State {
    if (-not (Test-Path $stateFile)) { throw 'launch していません（state.json がありません）' }
    # どの手も最初にここを通るので、鍵に「いま使った」の印を付ける（持ったまま使わない鍵は、ほかへ渡る）
    Update-LockTouch
    Get-Content $stateFile -Raw -Encoding UTF8 | ConvertFrom-Json
}

# 入力を送る前に呼ぶ。launch -Hold の窓（ユーザーの試しの窓）なら、送らずに止まる
function Assert-NotHeld($state) {
    if ($state.hold) {
        throw 'この窓は launch -Hold で起動した、ユーザーの試しの窓です。入力は送りません（自分で確かめるなら、ユーザーの試しが終わってから stop して launch し直す）'
    }
}

function Get-JadeWindow($state) {
    $p = Get-Process -Id $state.pid -ErrorAction SilentlyContinue
    if (-not $p) {
        $lock = Read-Lock
        if ($lock -and $lock.repo -ne $repo) {
            throw "起動したプロセス（PID $($state.pid)）がありません。画面の鍵を 10 分使わなかったので、別の作業ツリー（$($lock.repo)）へ渡りました。launch からやり直してください"
        }
        throw "起動したプロセス（PID $($state.pid)）がありません"
    }
    $h = [JadeWin]::MainOf([uint32]$p.Id)
    if ($h -eq [IntPtr]::Zero -or -not [JadeWin]::IsWindowVisible($h)) { throw 'ウィンドウがまだありません（隠れているときは、トレイのメニューの「開く」で出す）' }
    $h
}

# ユーザーが同じ PC で打っている間は、窓を前に出さずに待つ。前に出すと、ユーザーの打った字がこのアプリに入り、
# こちらの送ったキー（Alt を含む）がユーザーのアプリに入る（2026-11-28 に、撮り比べの検索欄に字が混ざって分かった）。
# 最後の入力がこの道具の送った分なら待たない。待つのは 1 回の呼び出しで合わせて 60 秒まで（それを過ぎたら進む）
$script:ownTick = [uint32]0
$script:idleBudgetMs = 60000
function Wait-UserIdle {
    $waited = $false
    while ($script:idleBudgetMs -gt 0 -and [JadeWin]::LastInputTick() -ne $script:ownTick -and [JadeWin]::IdleMs() -lt 2000) {
        if (-not $waited) { Write-Host 'ユーザーが操作しているので、手が止まるのを待ちます'; $waited = $true }
        Start-Sleep -Milliseconds 250
        $script:idleBudgetMs -= 250
    }
}
# この道具が入力を送った直後に呼ぶ（次の Wait-UserIdle が、自分の入力で待たないように）
function Set-OwnInput { $script:ownTick = [JadeWin]::LastInputTick() }

# ウィンドウを前に出す。$must が真（既定）のとき、前に出せなければ止まる。
# 前に出せないままキーやクリックを送ると、ユーザーが使っている別のアプリに入る（2026-11-28 に、全選択とコピーが
# ユーザーの窓に入った疑いが出た）。画像を撮るだけのとき（PrintWindow。前に出ていなくても撮れる）は $must を偽にする
function Set-JadeFront($h, [bool]$must = $true) {
    Wait-UserIdle
    for ($try = 0; $try -lt 3; $try++) {
        if ([JadeWin]::GetForegroundWindow() -eq $h) { return }
        [void][JadeWin]::ShowWindow($h, 9)
        [void][JadeWin]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 300
        if ([JadeWin]::GetForegroundWindow() -eq $h) { return }
        # 別のアプリが前にあると SetForegroundWindow が効かないので、Alt を押して離してから呼ぶ（最初の試しで効かなかったときだけ）
        [JadeWin]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero)
        [JadeWin]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero)
        [void][JadeWin]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 300
    }
    if ([JadeWin]::GetForegroundWindow() -eq $h) { return }
    if ($must) { throw 'jade-gpui のウィンドウを前に出せませんでした。キーとクリックは送っていません（ユーザーのアプリに入るのを防ぐため）。時間を置いて試してください' }
}

# 画面の鍵の中身: { repo, pid, at, touched }。pid は起動したアプリ（起動する前は 0）。touched は最後にこの道具を使った時刻
function Read-Lock {
    try { Get-Content $lockFile -Raw -Encoding UTF8 -ErrorAction Stop | ConvertFrom-Json } catch { $null }
}

# 鍵が古いわけ（'' は古くない。'dead' は持ち主のアプリが無い、'idle' は持ったまま長く使っていない）。判断は screen-lock.ps1
function Get-LockExpiry($lock) {
    $alive = [int]$lock.pid -ne 0 -and [bool](Get-Process -Id ([int]$lock.pid) -ErrorAction SilentlyContinue)
    Test-LockExpired $lock $alive (Get-Date)
}

# 鍵が古いか: 持ち主のアプリが終わっている、起動する前（pid 0）のまま 2 分たった、または持ったまま 10 分使っていない
function Test-LockStale($lock) {
    if (-not $lock) {
        # 読めない鍵: 無いか、書いている途中。書いている途中のものは古いと見なさない（10 秒たっても読めなければ古い）
        $f = Get-Item $lockFile -ErrorAction SilentlyContinue
        return (-not $f) -or ((Get-Date) - $f.LastWriteTime).TotalSeconds -gt 10
    }
    (Get-LockExpiry $lock) -ne ''
}

function Write-Lock($procId) {
    $now = (Get-Date).ToString('o')
    @{ repo = $repo; pid = $procId; at = $now; touched = $now } | ConvertTo-Json | Set-Content $lockFile -Encoding UTF8
}

# 自分の鍵に「いま使った」の印を付ける。鍵を持ったまま 10 分この印が付かなければ、ほかの作業ツリーへ渡る
function Update-LockTouch {
    $lock = Read-Lock
    if ($lock -and $lock.repo -eq $repo -and [int]$lock.pid -ne 0) {
        @{ repo = $repo; pid = [int]$lock.pid; at = $lock.at; touched = (Get-Date).ToString('o') } |
            ConvertTo-Json | Set-Content $lockFile -Encoding UTF8
    }
}

# 古い画面の鍵を外す。外す権利の鍵（.takeover）を取れた会話だけが、取ったあとに読み直して、まだ古ければ消す
function Remove-StaleLock {
    $takeover = "$lockFile.takeover"
    # 外す途中で終わった会話の権利の鍵は、1 分たてば外す
    $t = Get-Item $takeover -ErrorAction SilentlyContinue
    if ($t -and ((Get-Date) - $t.LastWriteTime).TotalSeconds -gt 60) { Remove-Item $takeover -Force -ErrorAction SilentlyContinue }
    try {
        $fs = [IO.File]::Open($takeover, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
        $fs.Close()
    } catch [IO.IOException] {
        Start-Sleep -Milliseconds 500
        return
    }
    try {
        $lock = Read-Lock
        if (Test-LockStale $lock) {
            # 持ったまま使っていない鍵は、持ち主のアプリを閉じてから外す。開いたままだと、持ち主が後で
            # キーを送ったときに、こちらの操作の最中にそのウィンドウが前へ出る（アプリは一時 Vault の確かめ用）
            if ($lock -and (Get-LockExpiry $lock) -eq 'idle') {
                $p = Get-Process -Id ([int]$lock.pid) -ErrorAction SilentlyContinue
                if ($p -and $p.Path -like '*jade-gpui.exe') {
                    Write-Host "画面の鍵を 10 分使っていない作業ツリー（$($lock.repo)）のアプリを閉じて、鍵を受け取ります"
                    Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
                    $p.WaitForExit(5000) | Out-Null
                }
            }
            Remove-Item $lockFile -Force -ErrorAction SilentlyContinue
        }
    } finally {
        Remove-Item $takeover -Force -ErrorAction SilentlyContinue
    }
}

# 画面の鍵を取る。CreateNew は 1 つの会話しか成功しないので、同時に取りに来ても 2 つは取れない
function Get-ScreenLock {
    $deadline = (Get-Date).AddMinutes(120)
    # 順番待ちの札（待ち始めた時刻の順に並ぶ名前）。待つことになったら置き、鍵を取るか諦めたら消す
    $queueDir = Join-Path $env:TEMP 'jade-verify-queue'
    $ticket = $null
    $loops = 0
    try {
        while ($true) {
            [void](New-Item -ItemType Directory -Force $queueDir)
            # 待っている間は、札を更新し続ける（更新の止まった札は、待つのをやめた作業のものとして飛ばされる）
            if ($ticket) { Set-Content $ticket '' -Encoding ASCII }
            $now = Get-Date
            $tickets = @(Get-ChildItem $queueDir -Filter '*.t' -ErrorAction SilentlyContinue |
                ForEach-Object { [pscustomobject]@{ Name = $_.Name; Touched = $_.LastWriteTime; Path = $_.FullName } })
            # 5 分より長く更新の無い札は片付ける
            foreach ($t in $tickets) {
                if (($now - $t.Touched).TotalSeconds -gt 300) { Remove-Item $t.Path -Force -ErrorAction SilentlyContinue }
            }
            $mine = if ($ticket) { Split-Path $ticket -Leaf } else { $null }
            # 先に待ち始めた作業がいる間は、鍵を取りに行かない（判断は screen-lock.ps1 の Test-QueueTurn）
            if (Test-QueueTurn $tickets $mine $now) {
                try {
                    $fs = [IO.File]::Open($lockFile, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
                    # 中身も同じ開き方のうちに書く（空の鍵を、ほかの会話が壊れた鍵と読まないように）
                    $json = [Text.Encoding]::UTF8.GetBytes((@{ repo = $repo; pid = 0; at = (Get-Date).ToString('o') } | ConvertTo-Json))
                    $fs.Write($json, 0, $json.Length)
                    $fs.Close()
                    return
                } catch [IO.IOException] {
                    if (Test-LockStale (Read-Lock)) {
                        # 古い鍵を外すのは 1 つの会話ずつ（外す権利の鍵を CreateNew で取る）。同時に外すと、
                        # 先に外して取り直した会話の新しい鍵まで後の会話が消し、2 つが同時に画面を使う（2026-11-28 に起きた）
                        Remove-StaleLock
                        continue
                    }
                }
            }
            if (-not $ticket) {
                $ticket = Join-Path $queueDir ('{0:D20}-{1}-{2}.t' -f (Get-Date).Ticks, $repoKey, $PID)
                Set-Content $ticket '' -Encoding ASCII
            }
            $lock = Read-Lock
            if ((Get-Date) -gt $deadline) { throw "120 分待っても画面の鍵が空きません（使っている作業ツリー: $($lock.repo)）" }
            # 知らせは 30 秒ごとに 1 回
            if ($loops % 10 -eq 0) { Write-Output "画面を別の作業ツリーが使っています（$($lock.repo)）。順番を待ちます" }
            $loops++
            Start-Sleep -Seconds 3
        }
    } finally {
        if ($ticket) { Remove-Item $ticket -Force -ErrorAction SilentlyContinue }
    }
}

# 自分の鍵なら返す
function Remove-ScreenLock {
    $lock = Read-Lock
    if ($lock -and $lock.repo -eq $repo) { Remove-Item $lockFile -Force -ErrorAction SilentlyContinue }
}

function Start-Jade($exe, $state) {
    # APPDATA を一時フォルダに向け、ユーザーの設定・下書き・履歴に触れない（この PowerShell の中だけで変わる）
    $env:APPDATA = $state.appData
    $env:LOCALAPPDATA = $state.appData
    # ShellExecute で起動して、ハンドルを受け継がせない。受け継ぐと、呼び出し元のパイプが閉じず、
    # パイプの先（| Select-Object など）が終わりを待ち続けて止まる。出力のリダイレクトを付けると受け継ぐので付けない
    $p = if ($state.vault) {
        Start-Process $exe -ArgumentList ('"' + $state.vault + '"') -PassThru
    } else {
        Start-Process $exe -PassThru
    }
    $state.pid = $p.Id
    # stop が、起動したプロセスかを exe の名前によらず見分けるため（PID と起動した時刻の組は、ほかのプロセスと重ならない）
    $state.exe = $exe
    $state.started = $p.StartTime.ToFileTimeUtc()
    $state | ConvertTo-Json | Set-Content $stateFile -Encoding UTF8
    Write-Lock $p.Id
    # ウィンドウが出るまで待つ（20 秒まで）
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 500
        $p.Refresh()
        if ($p.HasExited) { throw "起動してすぐに終わりました（終了コード $($p.ExitCode)）" }
        if ($p.MainWindowHandle -ne [IntPtr]::Zero) { break }
    }
    if ($p.MainWindowHandle -eq [IntPtr]::Zero) { throw '20 秒待ってもウィンドウが出ません' }
    # 一覧の読み込みを待つ
    Start-Sleep -Seconds 2
    $p
}

function Save-Shot($state, $h, $name) {
    Set-JadeFront $h
    $r = New-Object JadeWin+RECT
    [void][JadeWin]::GetWindowRect($h, [ref]$r)
    $w = $r.Right - $r.Left; $hgt = $r.Bottom - $r.Top
    $bmp = New-Object Drawing.Bitmap $w, $hgt
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
    if (-not $name) { $name = Get-Date -Format 'HHmmss' }
    $out = Join-Path $state.evidence "$name.png"
    $bmp.Save($out, [Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
    $out
}

# ウィンドウの中身（枠と影を除いたクライアント領域）だけを撮る。Electron 版の capturePage と同じ範囲で比べるため。
# 画面からは写さず、PrintWindow（PW_RENDERFULLCONTENT）でウィンドウ自身に描かせる。
# ほかのウィンドウが上に重なっても、その絵が写り込まない
function Save-ClientShot($state, $h, $name) {
    # PrintWindow は前に出ていなくても撮れるので、前に出せなくても止めない
    Set-JadeFront $h $false
    $w = New-Object JadeWin+RECT
    [void][JadeWin]::GetWindowRect($h, [ref]$w)
    $c = New-Object JadeWin+RECT
    [void][JadeWin]::GetClientRect($h, [ref]$c)
    $p = New-Object JadeWin+POINT
    [void][JadeWin]::ClientToScreen($h, [ref]$p)
    $full = New-Object Drawing.Bitmap ($w.Right - $w.Left), ($w.Bottom - $w.Top)
    $g = [Drawing.Graphics]::FromImage($full)
    $hdc = $g.GetHdc()
    $ok = [JadeWin]::PrintWindow($h, $hdc, 2)
    $g.ReleaseHdc($hdc); $g.Dispose()
    if (-not $ok) { $full.Dispose(); throw 'PrintWindow で撮れません' }
    $bmp = $full.Clone((New-Object Drawing.Rectangle ($p.X - $w.Left), ($p.Y - $w.Top), $c.Right, $c.Bottom), $full.PixelFormat)
    $out = Join-Path $state.evidence "$name.png"
    $bmp.Save($out, [Drawing.Imaging.ImageFormat]::Png)
    $full.Dispose(); $bmp.Dispose()
    $out
}

function Send-Text($text) {
    foreach ($c in $text.ToCharArray()) { [JadeWin]::TypeChar($c); Start-Sleep -Milliseconds 20 }
    Start-Sleep -Milliseconds 300
}

# 修飾キー（"ctrl"・"shift"・"alt" を + でつなぐ。空なら何も押さない）を押す / 離す
$modKeys = @{ ctrl = 0x11; shift = 0x10; alt = 0x12 }
function Set-Mods($mods, [bool]$down) {
    if (-not $mods) { return }
    foreach ($m in $mods -split '\+') {
        $vk = $modKeys[$m.ToLowerInvariant()]
        if (-not $vk) { throw "知らない修飾キーです: $m" }
        [JadeWin]::keybd_event([byte]$vk, 0, $(if ($down) { 0 } else { 2 }), [UIntPtr]::Zero)
    }
    Start-Sleep -Milliseconds 50
}

# button: left（既定）か right。mods: 押しながらクリックする修飾キー（"ctrl" など）
function Send-Click($h, $cx, $cy, $mods = '', $button = 'left') {
    Set-JadeFront $h
    $r = New-Object JadeWin+RECT
    [void][JadeWin]::GetWindowRect($h, [ref]$r)
    Assert-InWindow $r $cx $cy
    [void][JadeWin]::SetCursorPos($r.Left + $cx, $r.Top + $cy)
    $down, $up = if ($button -eq 'right') { 0x8, 0x10 } else { 0x2, 0x4 }
    Set-Mods $mods $true
    [JadeWin]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero)
    [JadeWin]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero)
    Set-Mods $mods $false
    Start-Sleep -Milliseconds 300
}

# (x, y) でホイールを回す。notches が正なら奥へ（上へ）、負なら手前へ。mods を押しながら回す
function Send-Wheel($h, $cx, $cy, $notches, $mods = '') {
    Set-JadeFront $h
    $r = New-Object JadeWin+RECT
    [void][JadeWin]::GetWindowRect($h, [ref]$r)
    Assert-InWindow $r $cx $cy
    [void][JadeWin]::SetCursorPos($r.Left + $cx, $r.Top + $cy)
    [JadeWin]::mouse_event(0x1, 0, 0, 0, [UIntPtr]::Zero)
    Set-Mods $mods $true
    $n = [Math]::Abs($notches)
    # dwData は符号付きの値をそのままのビットで DWORD に入れる（手前へは -120）
    $delta = [BitConverter]::ToUInt32([BitConverter]::GetBytes([int](120 * [Math]::Sign($notches))), 0)
    for ($i = 0; $i -lt $n; $i++) {
        [JadeWin]::mouse_event(0x800, 0, 0, $delta, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 60
    }
    Set-Mods $mods $false
    Start-Sleep -Milliseconds 300
}

# 押したまま (x1, y1) から (x2, y2) へ動かして離す。アプリがドラッグと分かるよう、少しずつ動かす。mods を押しながらドラッグする
function Send-Drag($h, $x1, $y1, $x2, $y2, $mods = '') {
    Set-JadeFront $h
    $r = New-Object JadeWin+RECT
    [void][JadeWin]::GetWindowRect($h, [ref]$r)
    # 押す前に、つかむ所と離す所の両方を確かめる
    Assert-InWindow $r $x1 $y1
    Assert-InWindow $r $x2 $y2
    [void][JadeWin]::SetCursorPos($r.Left + $x1, $r.Top + $y1)
    Set-Mods $mods $true
    [JadeWin]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 100
    $steps = 15
    for ($i = 1; $i -le $steps; $i++) {
        $px = $x1 + [int](($x2 - $x1) * $i / $steps)
        $py = $y1 + [int](($y2 - $y1) * $i / $steps)
        [void][JadeWin]::SetCursorPos($r.Left + $px, $r.Top + $py)
        # SetCursorPos だけでは WM_MOUSEMOVE が届かないことがあるので、0 の移動も送る
        [JadeWin]::mouse_event(0x1, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 30
    }
    Start-Sleep -Milliseconds 100
    [JadeWin]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero)
    Set-Mods $mods $false
    Start-Sleep -Milliseconds 300
}

# クリップボードに画像（PNG のファイル）を入れる。Snipping Tool・PrintScreen のコピーと同じく、ビットマップとして入る
function Set-ClipImage($path) {
    $img = [Drawing.Image]::FromFile((Resolve-Path $path).Path)
    [Windows.Forms.Clipboard]::SetImage($img)
    $img.Dispose()
}

switch ($Command) {
    'launch' {
        if (Test-Path $stateFile) { throw '前の launch が残っています。先に stop してください' }
        $exe = Join-Path $repo 'target\release\jade-gpui.exe'
        if ($ExePath) { $exe = (Resolve-Path $ExePath).Path }
        if (-not (Test-Path $exe)) { throw "ビルドがありません: $exe（cargo build --release -p jade-gpui）" }
        if (-not $NoVault -and -not (Test-Path $Vault)) { throw "Vault がありません: $Vault" }
        Get-ScreenLock
        $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
        $vaultCopy = if ($NoVault) { '' } else { Join-Path $work 'Vault' }
        $appData = Join-Path $work 'AppData'
        $evidence = Join-Path $repo ".audit\verify\$stamp"
        New-Item -ItemType Directory -Force $appData, $evidence | Out-Null
        if ($UiState) {
            New-Item -ItemType Directory -Force (Join-Path $appData 'jade-gpui') | Out-Null
            Copy-Item $UiState (Join-Path $appData 'jade-gpui\ui-state.json')
        }
        # 実 Vault は開かない。コピーを開く
        if (-not $NoVault) { Copy-Item $Vault $vaultCopy -Recurse }
        $state = [ordered]@{ pid = 0; vault = $vaultCopy; appData = $appData; evidence = $evidence; hold = [bool]$Hold }
        $p = Start-Jade $exe $state
        Write-Output "起動しました: PID $($p.Id)"
        if ($Hold) { Write-Output 'ユーザーの試しの窓です（-Hold）。run・keys・text・click は送りません' }
        Write-Output "Vault のコピー: $vaultCopy"
        Write-Output "証拠: $evidence"
    }
    'relaunch' {
        $s = Read-State
        # ユーザーの試しの窓は閉じない（閉じる操作を送ってから起動し直すので、入力と同じく止まる）
        Assert-NotHeld $s
        # 試しの窓の印（-Hold）も引き継ぐ
        $state = [ordered]@{ pid = $s.pid; vault = $s.vault; appData = $s.appData; evidence = $s.evidence; hold = [bool]$s.hold }
        $p = Get-Process -Id $state.pid -ErrorAction SilentlyContinue
        if ($p) {
            # 強制終了ではなく、ウィンドウを閉じる操作で終わらせる（下書きの保存など、閉じるときの処理を通すため）
            $main = [JadeWin]::MainOf([uint32]$p.Id)
            [void][JadeWin]::PostMessage($main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) # WM_CLOSE（× と同じ）
            # 既定の「× を押したとき: トレイに隠す」では、閉じる処理（下書きの保存など）を通したあと窓を隠して残る。
            # 本体の窓が隠れたら常駐しているので、launch した PID を止める
            for ($i = 0; $i -lt 20 -and -not $p.WaitForExit(500); $i++) {
                if (-not [JadeWin]::IsWindowVisible($main)) { Stop-Process -Id $p.Id -Force; $p.WaitForExit(5000) | Out-Null }
            }
            if (-not $p.HasExited) { throw '閉じる操作から 10 秒たっても終わりません。確認の窓が出ていないか shot で見てください' }
        }
        $exe = Join-Path $repo 'target\release\jade-gpui.exe'
        # launch と同じく、-ExePath があればその exe で起動し直す（道具のテストは、無い exe を渡して、起動まで進んだら失敗にする）
        if ($ExePath) { $exe = $ExePath }
        $p = Start-Jade $exe $state
        Write-Output "起動し直しました: PID $($p.Id)"
    }
    'doctor' {
        $state = Read-State
        $h = Get-JadeWindow $state
        $r = New-Object JadeWin+RECT
        [void][JadeWin]::GetWindowRect($h, [ref]$r)
        Write-Output "PID $($state.pid) は動いています。ウィンドウ: $($r.Left),$($r.Top) から $($r.Right),$($r.Bottom)"
        Write-Output "APPDATA: $($state.appData)"
    }
    'shot' {
        $state = Read-State
        Save-Shot $state (Get-JadeWindow $state) $Arg
    }
    'keys' {
        $state = Read-State
        Assert-NotHeld $state
        Set-JadeFront (Get-JadeWindow $state)
        [Windows.Forms.SendKeys]::SendWait($Arg)
        Start-Sleep -Milliseconds 300
    }
    'text' {
        $state = Read-State
        Assert-NotHeld $state
        Set-JadeFront (Get-JadeWindow $state)
        Send-Text $Arg
    }
    'click' {
        $state = Read-State
        Assert-NotHeld $state
        Send-Click (Get-JadeWindow $state) $X $Y
    }
    'run' {
        # 手順のファイル: 1 行に 1 手。空行と # で始まる行は飛ばす
        $state = Read-State
        Assert-NotHeld $state
        $h = Get-JadeWindow $state
        $lines = [IO.File]::ReadAllLines((Resolve-Path $Arg).Path)
        # mdown の後に手が投げても、mup を書き忘れても、左ボタンを離す（held-button.ps1）
        Invoke-ReleasingLeft -Release { [JadeWin]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero) } -Body {
        foreach ($line in $lines) {
            if ($line.Trim() -eq '' -or $line.TrimStart().StartsWith('#')) { continue }
            # 長い手順の途中で鍵が古くならないように、手ごとに「いま使った」の印を付ける
            Update-LockTouch
            $verb, $rest = $line -split ' ', 2
            switch ($verb) {
                'keys' { Set-JadeFront $h; [Windows.Forms.SendKeys]::SendWait($rest); Start-Sleep -Milliseconds 300 }
                'text' { Set-JadeFront $h; Send-Text $rest }
                # scan <16 進> …（スキャンコードで順に押す。IME を通る。29=半角/全角 79=変換 7B=無変換。例: scan 29 1E）
                'scan' { Set-JadeFront $h; foreach ($c in $rest -split ' ') { [JadeWin]::PressScan([Convert]::ToUInt16($c, 16)); Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 300 }
                # click <x> <y> [修飾キー]（例: click 300 200 ctrl）
                'click' { $a = $rest -split ' '; Send-Click $h ([int]$a[0]) ([int]$a[1]) $a[2] }
                'rclick' { $a = $rest -split ' '; Send-Click $h ([int]$a[0]) ([int]$a[1]) $a[2] 'right' }
                # drag <x1> <y1> <x2> <y2> [修飾キー]（例: drag 100 200 300 260 shift+alt）
                'drag' { $a = $rest -split ' '; Send-Drag $h ([int]$a[0]) ([int]$a[1]) ([int]$a[2]) ([int]$a[3]) $a[4] }
                # wheel <x> <y> <目盛り> [修飾キー]（目盛りが正なら奥へ。例: wheel 500 300 2 ctrl）
                'wheel' { $a = $rest -split ' '; Send-Wheel $h ([int]$a[0]) ([int]$a[1]) ([int]$a[2]) $a[3] }
                # クリップボードに画像を入れる（clipimage <PNG のパス>）・文字を入れる（cliptext <文字>）
                'clipimage' { Set-ClipImage $rest }
                'cliptext' { [Windows.Forms.Clipboard]::SetText($rest) }
                # 押さずに動かす（リンクのプレビューなど、マウスを乗せると出るものを見る）
                'move' {
                    $cx, $cy = $rest -split ' '
                    Set-JadeFront $h
                    $r = New-Object JadeWin+RECT
                    [void][JadeWin]::GetWindowRect($h, [ref]$r)
                    Assert-InWindow $r $cx $cy
                    [void][JadeWin]::SetCursorPos($r.Left + [int]$cx, $r.Top + [int]$cy)
                    [JadeWin]::mouse_event(0x1, 0, 0, 0, [UIntPtr]::Zero)
                    Start-Sleep -Milliseconds 300
                }
                'shot' { Save-Shot $state $h $rest }
                # ウィンドウの中身だけを撮る（枠と影を除く）
                'cshot' { Save-ClientShot $state $h $rest }
                # ウィンドウの中身の左上からの位置をクリックする（cshot の画像の位置と同じ）
                'cclick' {
                    $cx, $cy = $rest -split ' '
                    $w = New-Object JadeWin+RECT
                    [void][JadeWin]::GetWindowRect($h, [ref]$w)
                    $p = New-Object JadeWin+POINT
                    [void][JadeWin]::ClientToScreen($h, [ref]$p)
                    Send-Click $h ($p.X - $w.Left + [int]$cx) ($p.Y - $w.Top + [int]$cy)
                }
                # 右クリック（中身の左上からの位置）
                'crclick' {
                    $cx, $cy = $rest -split ' '
                    $w = New-Object JadeWin+RECT
                    [void][JadeWin]::GetWindowRect($h, [ref]$w)
                    $p = New-Object JadeWin+POINT
                    [void][JadeWin]::ClientToScreen($h, [ref]$p)
                    Send-Click $h ($p.X - $w.Left + [int]$cx) ($p.Y - $w.Top + [int]$cy) '' 'right'
                }
                # ダブルクリック（中身の左上からの位置）。cclick を 2 回並べると、間に前面へ出す処理と 300ms の待ちが入り、
                # OS のダブルクリックの間隔に収まらないことがあるので、押して離すを続けて 2 回送る
                'cdclick' {
                    $cx, $cy = $rest -split ' '
                    $w = New-Object JadeWin+RECT
                    [void][JadeWin]::GetWindowRect($h, [ref]$w)
                    $p = New-Object JadeWin+POINT
                    [void][JadeWin]::ClientToScreen($h, [ref]$p)
                    Set-JadeFront $h
                    Assert-InWindow $w ($p.X - $w.Left + [int]$cx) ($p.Y - $w.Top + [int]$cy)
                    [void][JadeWin]::SetCursorPos($p.X + [int]$cx, $p.Y + [int]$cy)
                    foreach ($i in 1..2) {
                        [JadeWin]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero)
                        [JadeWin]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero)
                        Start-Sleep -Milliseconds 60
                    }
                    Start-Sleep -Milliseconds 300
                }
                # 今のマウスのポインターの形を出す（cursor <名前>。画像に写らないので、OS に聞く。名前は出力の印）。
                #   OS の標準の形（矢印・I ビーム・指・左右・上下）と同じ物なら、その名前（arrow・ibeam・hand・sizewe・sizens）
                'cursor' {
                    $ci = New-Object JadeWin+CURSORINFO
                    $ci.cbSize = [Runtime.InteropServices.Marshal]::SizeOf($ci)
                    [void][JadeWin]::GetCursorInfo([ref]$ci)
                    $names = @{ 32512 = 'arrow'; 32513 = 'ibeam'; 32649 = 'hand'; 32644 = 'sizewe'; 32645 = 'sizens' }
                    $shape = "other(0x{0:x})" -f $ci.hCursor.ToInt64()
                    foreach ($id in $names.Keys) {
                        if ([JadeWin]::LoadCursor([IntPtr]::Zero, [IntPtr]$id) -eq $ci.hCursor) { $shape = $names[$id] }
                    }
                    Write-Output "cursor $rest = $shape"
                }
                'wait' { Start-Sleep -Milliseconds ([int]$rest) }
                # 左ボタンを押したままにする（mdown <x> <y>。ウィンドウの左上からの位置）・離す（mup）。
                # 間に move と cshot を挟むと、ドラッグの途中の画面（タブを落とす先の面など）を撮れる
                'mdown' {
                    $cx, $cy = $rest -split ' '
                    Set-JadeFront $h
                    $r = New-Object JadeWin+RECT
                    [void][JadeWin]::GetWindowRect($h, [ref]$r)
                    Assert-InWindow $r $cx $cy
                    [void][JadeWin]::SetCursorPos($r.Left + [int]$cx, $r.Top + [int]$cy)
                    # 押す前に印を立てる（押した直後に投げても、離し損ねないように）
                    Set-LeftHeld $true
                    [JadeWin]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero)
                    Start-Sleep -Milliseconds 100
                }
                'mup' { [JadeWin]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero); Set-LeftHeld $false; Start-Sleep -Milliseconds 300 }
                default { throw "知らない手です: $line" }
            }
            # 入力を送る手の後だけ印を付ける（wait の間にユーザーが打った分を、自分の入力と取り違えないように）
            if ($verb -ne 'wait') { Set-OwnInput }
        }
        }
    }
    'stop' {
        if (-not (Test-Path $stateFile)) { Write-Output 'launch したものはありません'; break }
        $state = Read-State
        # 名前では止めない。launch で起動した PID だけを止める。PID がそのあと別のプロセスに使い回されていたら止めない
        #   （起動した時刻で見分ける。-ExePath の exe は名前が jade-gpui.exe とは限らない。2026-12-04 に after.exe の窓が残った。
        #   テストは tools\test-drive-stop.ps1）。時刻を書いていない前の state.json は、前と同じく exe の名前で見る
        $p = Get-Process -Id $state.pid -ErrorAction SilentlyContinue
        #   起動した時刻が読めない（System・管理者・ほかのユーザーのプロセスに使い回された）ものは、自分のでないとみなし、
        #   止めずに片付けへ進む（読めないまま比べると例外で止まり、Vault のコピー・state.json・画面の鍵が残った。2026-12-04）
        $mine = if (-not $p) { $false }
            elseif ($state.started) { $null -ne $p.StartTime -and $p.StartTime.ToFileTimeUtc() -eq [long]$state.started }
            else { $p.Path -like '*jade-gpui.exe' }
        if ($mine) { Stop-Process -Id $state.pid -Force; $p.WaitForExit(5000) | Out-Null }
        @($state.vault, $state.appData) | Where-Object { $_ } | ForEach-Object { Remove-Item $_ -Recurse -Force -ErrorAction SilentlyContinue }
        Remove-Item $stateFile -Force
        Remove-ScreenLock
        Write-Output "止めました。証拠は残しています: $($state.evidence)"
    }
}
