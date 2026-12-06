# 画面に出さずにアプリを動かす道具（dot-source して使う。check.ps1 が使う）。
#   Windows の別のデスクトップ（CreateDesktop）を作り、そこでプロセスを起こす。別のデスクトップの窓は、
#   ユーザーが見ている画面には出ない（切り替えない限り見えない）。JADE_E2E=1 と違い、アプリはふだんの作りのまま動く
#   （更新の確認もする）ので、配り方の確かめに使う。
#   起こしたプロセスの環境変数は、この PowerShell の環境変数を引き継ぐ（APPDATA などを一時フォルダに向けてから呼ぶ）

Add-Type @'
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class HiddenDesk {
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr CreateDesktop(string name, IntPtr dev, IntPtr mode, int flags, uint access, IntPtr sa);
    [DllImport("user32.dll", SetLastError = true)] static extern bool CloseDesktop(IntPtr h);
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr desk, EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct STARTUPINFO {
        public int cb; public string lpReserved; public string lpDesktop; public string lpTitle;
        public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
        public short wShowWindow, cbReserved2; public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
    }
    [StructLayout(LayoutKind.Sequential)] struct PROCESS_INFORMATION { public IntPtr hProcess, hThread; public int dwProcessId, dwThreadId; }
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CreateProcess(string app, string cmd, IntPtr pa, IntPtr ta, bool inherit, uint flags, IntPtr env, string cwd, ref STARTUPINFO si, out PROCESS_INFORMATION pi);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
    [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr h, out uint code);
    [DllImport("kernel32.dll")] static extern bool TerminateProcess(IntPtr h, uint code);

    // 起こして終わるのを待ち、終了コードを返す。timeoutMs を過ぎたら止めて -1 を返す
    // （インストーラーが確認の窓を出して止まったときなど。隠したデスクトップの窓は誰も押せない）
    public static long Run(string desktop, string commandLine, uint timeoutMs) {
        var si = new STARTUPINFO();
        si.cb = Marshal.SizeOf(si);
        si.lpDesktop = "WinSta0\\" + desktop;
        PROCESS_INFORMATION pi;
        if (!CreateProcess(null, commandLine, IntPtr.Zero, IntPtr.Zero, false, 0, IntPtr.Zero, null, ref si, out pi))
            throw new System.ComponentModel.Win32Exception();
        try {
            if (WaitForSingleObject(pi.hProcess, timeoutMs) != 0) { TerminateProcess(pi.hProcess, 1); return -1; }
            uint code; GetExitCodeProcess(pi.hProcess, out code);
            return code;
        } finally { CloseHandle(pi.hThread); CloseHandle(pi.hProcess); }
    }

    // DESKTOP_ALL_ACCESS 相当（GENERIC_ALL）。名前はこのセッションの WinSta0 の中で決まる
    public static IntPtr Create(string name) {
        IntPtr h = CreateDesktop(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
        if (h == IntPtr.Zero) throw new System.ComponentModel.Win32Exception();
        return h;
    }
    public static void Close(IntPtr h) { CloseDesktop(h); }

    public static int Start(string desktop, string commandLine) {
        var si = new STARTUPINFO();
        si.cb = Marshal.SizeOf(si);
        si.lpDesktop = "WinSta0\\" + desktop;
        PROCESS_INFORMATION pi;
        if (!CreateProcess(null, commandLine, IntPtr.Zero, IntPtr.Zero, false, 0, IntPtr.Zero, null, ref si, out pi))
            throw new System.ComponentModel.Win32Exception();
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
        return pi.dwProcessId;
    }

    // pid の窓を「ハンドル|見えるか|題」で返す。desk が 0 なら、ユーザーが見ているデスクトップを調べる
    public static List<string> Windows(IntPtr desk, int pid) {
        var r = new List<string>();
        EnumProc f = (h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid) {
                var sb = new StringBuilder(256); GetWindowText(h, sb, 256);
                r.Add(h.ToInt64() + "|" + IsWindowVisible(h) + "|" + sb);
            }
            return true;
        };
        if (desk == IntPtr.Zero) EnumWindows(f, IntPtr.Zero); else EnumDesktopWindows(desk, f, IntPtr.Zero);
        return r;
    }
}
'@

# 隠したデスクトップを作る。戻り値は { Name, Handle }。使い終わったら Close-HiddenDesktop
function New-HiddenDesktop {
    $name = "jade-dist-check-$PID"
    [pscustomobject]@{ Name = $name; Handle = [HiddenDesk]::Create($name) }
}

function Close-HiddenDesktop($Desk) { [HiddenDesk]::Close($Desk.Handle) }

# 隠したデスクトップでコマンドを起こし、プロセス ID を返す
function Start-OnDesktop($Desk, [string]$CommandLine) { [HiddenDesk]::Start($Desk.Name, $CommandLine) }

# 隠したデスクトップでコマンドを起こし、終わるのを待って終了コードを返す（$TimeoutSec を過ぎたら止めて -1）
function Invoke-OnDesktop($Desk, [string]$CommandLine, [int]$TimeoutSec = 120) {
    [HiddenDesk]::Run($Desk.Name, $CommandLine, [uint32]($TimeoutSec * 1000))
}

# pid の窓のうち、ユーザーの画面（ふだんのデスクトップ）にあるものの数。0 でなければ画面に出ている
function Get-VisibleWindowCount([int]$ProcessId) { @([HiddenDesk]::Windows([IntPtr]::Zero, $ProcessId)).Count }

# 隠したデスクトップの、pid の題が $Title の見える窓に閉じる合図（WM_CLOSE）を送る。送れたら true
function Close-AppWindow($Desk, [int]$ProcessId, [string]$Title) {
    foreach ($w in [HiddenDesk]::Windows($Desk.Handle, $ProcessId)) {
        $h, $visible, $t = $w.Split('|', 3)
        if ($visible -eq 'True' -and $t -eq $Title) {
            return [HiddenDesk]::PostMessage([IntPtr][long]$h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
        }
    }
    $false
}
