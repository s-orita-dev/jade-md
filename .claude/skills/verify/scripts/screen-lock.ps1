# drive.ps1 の画面の鍵が古いか（ほかの作業ツリーへ渡してよいか）の判断。
# 画面とキーボードは 1 組しかないので、鍵を持ったまま止まった会話があると、ほかの会話が全部待つ。
# 2026-11-29 に、手順を終えた後もアプリを開いたまま鍵を持ち続けた会話があり、30 分の待ちが出た。
# 判断を drive.ps1 から分けてあるのは、tools\test-drive-lock.ps1 が画面を使わずに確かめるため。

# 鍵を持ったまま、この分数より長く道具を使わなければ、ほかへ渡す
$script:LockIdleMinutes = 10

# 鍵が古いかを返す。'' は古くない、'dead' は持ち主のアプリが無い、'idle' はアプリはあるが長く使っていない。
#   $lock  … 鍵の中身 { repo, pid, at, touched }。pid は起動したアプリ（起動する前は 0）。touched は最後に道具を使った時刻
#   $alive … pid のアプリが生きているか
#   $now   … 今の時刻
function Test-LockExpired($lock, [bool]$alive, [datetime]$now) {
    if ([int]$lock.pid -eq 0) {
        # 起動する前のまま 2 分たった（起動に失敗して終わった会話の鍵）
        if (($now - [datetime]$lock.at).TotalSeconds -gt 120) { return 'dead' }
        return ''
    }
    if (-not $alive) { return 'dead' }
    # touched が無い鍵は、古い drive.ps1 が書いたもの。使うたびの印が無いので、時間では判断しない
    if ($lock.touched -and ($now - [datetime]$lock.touched).TotalMinutes -gt $script:LockIdleMinutes) { return 'idle' }
    ''
}

# ---- 順番待ち ----
# 鍵を待つ作業は、札（待ち始めた時刻の順に並ぶ名前のファイル）を置き、いちばん古い札の持ち主だけが鍵を取りに行く。
# 2026-11-29 に、画面を待つ作業が 7 つ並び、鍵が空くたびに取り合いになった。先に待ち始めた作業が 30 分待っても
# 取れずに止まり、後から来た作業が先に取った。

# 待っている間は数秒ごとに札を更新する。この秒数より長く更新が無い札は、待つのをやめた作業のものとして飛ばす
$script:TicketStaleSeconds = 45

# 自分の番かを返す。
#   $tickets … 札の一覧。Name は待ち始めた時刻の順に並ぶ名前、Touched は最後に更新した時刻
#   $mine    … 自分の札の名前。まだ置いていなければ $null
#   $now     … 今の時刻
# 生きている札のうち、いちばん古いものが自分なら真。まだ札を置いていないときは、生きている札が 1 つも無ければ真
# （待っている作業に割り込まない）
function Test-QueueTurn($tickets, $mine, [datetime]$now) {
    $live = @($tickets | Where-Object { $_ -and ($now - [datetime]$_.Touched).TotalSeconds -le $script:TicketStaleSeconds } | Sort-Object Name)
    if (-not $mine) { return $live.Count -eq 0 }
    $live.Count -eq 0 -or $live[0].Name -eq $mine
}
