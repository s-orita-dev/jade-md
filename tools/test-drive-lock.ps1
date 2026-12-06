# drive.ps1 の画面の鍵が、持ったまま使われていないときに、ほかの作業ツリーへ渡ることを確かめる（画面は操作しない）。
#   powershell -NoProfile -File tools\test-drive-lock.ps1    … 通れば終了コード 0、落ちれば 1
# 2026-11-29 に、ある作業ツリーが手順を終えた後もアプリを開いたまま鍵を持ち続け、ほかの会話と
# 取り込みの後の撮り比べが 30 分待って止まった。鍵が古いかは「アプリが終わっているか」だけで決めていたため。
$ErrorActionPreference = 'Stop'
$repo = Resolve-Path (Join-Path $PSScriptRoot '..')
$scripts = Join-Path $repo '.claude\skills\verify\scripts'
. (Join-Path $scripts 'screen-lock.ps1')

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
function Assert-Equal($actual, $expected) {
    if ($actual -ne $expected) { throw "期待は「$expected」、実際は「$actual」" }
}

$now = [datetime]'2026-11-29T00:52:00+09:00'
# 鍵を、ファイルから読んだときと同じ形（文字の日時）で作る
function New-Lock([int]$procId, [datetime]$at, $touched) {
    $h = @{ repo = 'C:\w\a'; pid = $procId; at = $at.ToString('o') }
    if ($touched) { $h.touched = ([datetime]$touched).ToString('o') }
    ($h | ConvertTo-Json | ConvertFrom-Json)
}

Test-Case 'アプリは生きているが、10 分より長く使っていない鍵は、渡せる（idle）' {
    # 実例: 00:31 に取り、00:37 を最後に使わず、00:52 になってもアプリを開いたまま
    $lock = New-Lock 52556 $now.AddMinutes(-21) $now.AddMinutes(-15)
    Assert-Equal (Test-LockExpired $lock $true $now) 'idle'
}
Test-Case '使っている最中（3 分前に使った）鍵は、渡さない' {
    $lock = New-Lock 52556 $now.AddMinutes(-40) $now.AddMinutes(-3)
    Assert-Equal (Test-LockExpired $lock $true $now) ''
}
Test-Case '古い形の鍵（touched が無い）は、アプリが生きている間は渡さない' {
    # 古い drive.ps1 を使っている作業ツリーは touched を書かないので、時間では判断しない
    $lock = New-Lock 52556 $now.AddMinutes(-40) $null
    Assert-Equal (Test-LockExpired $lock $true $now) ''
}
Test-Case 'アプリが終わっている鍵は、渡せる（dead）' {
    $lock = New-Lock 52556 $now.AddMinutes(-1) $now.AddMinutes(-1)
    Assert-Equal (Test-LockExpired $lock $false $now) 'dead'
}
Test-Case '起動する前（pid 0）のまま 2 分たった鍵は、渡せる（dead）' {
    Assert-Equal (Test-LockExpired (New-Lock 0 $now.AddMinutes(-3) $null) $false $now) 'dead'
}
Test-Case '起動する前（pid 0）でも、取ってすぐの鍵は渡さない' {
    Assert-Equal (Test-LockExpired (New-Lock 0 $now.AddSeconds(-30) $null) $false $now) ''
}

# drive.ps1 が、この仕組みを使っていること
Test-Case 'drive.ps1 が、鍵が古いかを Test-LockExpired で決め、使うたびに Update-LockTouch で印を付ける' {
    $text = [IO.File]::ReadAllText((Join-Path $scripts 'drive.ps1'))
    if ($text -notmatch 'Test-LockExpired') { throw 'drive.ps1 が Test-LockExpired を使っていない' }
    if (([regex]::Matches($text, 'Update-LockTouch')).Count -lt 3) { throw 'drive.ps1 が Update-LockTouch を、定義のほかに 2 か所以上で呼んでいない' }
}

# ---- 順番待ち ----
# 2026-11-29 に、画面を待つ作業が 7 つ並び、鍵が空くたびに 10 秒ごとの取り合いになった。先に待ち始めた作業が
# 30 分待っても取れずに止まり、後から来た作業が先に取った。待つ作業は札（待ち始めた時刻の順に並ぶ名前のファイル）を
# 置き、いちばん古い札の持ち主だけが鍵を取りに行く。
function New-Ticket([string]$name, [datetime]$touched) { [pscustomobject]@{ Name = $name; Touched = $touched } }

Test-Case '先に待ち始めた札があるうちは、自分の番ではない' {
    $tickets = @((New-Ticket '00000000000000000100-aaaa-1.t' $now), (New-Ticket '00000000000000000200-bbbb-2.t' $now))
    Assert-Equal (Test-QueueTurn $tickets '00000000000000000200-bbbb-2.t' $now) $false
    Assert-Equal (Test-QueueTurn $tickets '00000000000000000100-aaaa-1.t' $now) $true
}
Test-Case '待つのをやめた作業の札（45 秒より長く更新が無い）は飛ばす' {
    $tickets = @((New-Ticket '00000000000000000100-aaaa-1.t' $now.AddSeconds(-60)), (New-Ticket '00000000000000000200-bbbb-2.t' $now))
    Assert-Equal (Test-QueueTurn $tickets '00000000000000000200-bbbb-2.t' $now) $true
}
Test-Case '札が自分のものだけなら、自分の番' {
    $tickets = @((New-Ticket '00000000000000000200-bbbb-2.t' $now))
    Assert-Equal (Test-QueueTurn $tickets '00000000000000000200-bbbb-2.t' $now) $true
}
Test-Case '札をまだ置いていない作業は、ほかに待っている札があれば割り込まない' {
    $tickets = @((New-Ticket '00000000000000000100-aaaa-1.t' $now))
    Assert-Equal (Test-QueueTurn $tickets $null $now) $false
    Assert-Equal (Test-QueueTurn @() $null $now) $true
}
Test-Case 'drive.ps1 が、鍵を取りに行く前に Test-QueueTurn で順番を見る' {
    $text = [IO.File]::ReadAllText((Join-Path $scripts 'drive.ps1'))
    if ($text -notmatch 'Test-QueueTurn') { throw 'drive.ps1 が Test-QueueTurn を使っていない' }
}

if ($failed) {
    Write-Output "落ちたテスト: $failed"
    exit 1
}
Write-Output '全部通りました'
exit 0
