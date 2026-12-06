# drive.ps1 の run の mdown・mup で、左ボタンが押されたまま残らないことを確かめる（実際のマウスは押さない）。
#   powershell -NoProfile -File tools\test-drive-release.ps1    … 通れば終了コード 0、落ちれば 1
# ユーザーが同じ PC で作業しているので、押したまま残ると、ユーザーのマウスの動きがドラッグになる。
# 離す手（Release）を数える代わりの手に差し替えて、途中の手が投げても・mup を書き忘れても、1 回だけ離すことを見る。
$ErrorActionPreference = 'Stop'
$repo = Resolve-Path (Join-Path $PSScriptRoot '..')
$scripts = Join-Path $repo '.claude\skills\verify\scripts'
. (Join-Path $scripts 'held-button.ps1')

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

# 本体を動かし、離した回数と、外に出た例外の文を返す
function Invoke-Body([scriptblock]$body) {
    $script:released = 0
    $message = $null
    try {
        Invoke-ReleasingLeft -Body $body -Release { $script:released++ }
    } catch {
        $message = $_.Exception.Message
    }
    [pscustomobject]@{ Released = $script:released; Error = $message; Held = (Test-LeftHeld) }
}

Test-Case '押した後の手が投げても、1 回離して、例外はそのまま外へ出す' {
    $r = Invoke-Body { Set-LeftHeld $true; throw '前に出せません' }
    if ($r.Released -ne 1) { throw "離した回数が $($r.Released)" }
    if ($r.Error -ne '前に出せません') { throw "例外が $($r.Error)" }
    if ($r.Held) { throw '押している印が残った' }
}

Test-Case 'mup で離していれば、もう離さない' {
    $r = Invoke-Body { Set-LeftHeld $true; Set-LeftHeld $false }
    if ($r.Released -ne 0) { throw "離した回数が $($r.Released)" }
    if ($r.Error) { throw "例外が $($r.Error)" }
}

Test-Case 'mup を書き忘れたら、離してからエラーにする' {
    $r = Invoke-Body { Set-LeftHeld $true }
    if ($r.Released -ne 1) { throw "離した回数が $($r.Released)" }
    if ($r.Error -notmatch 'mup') { throw "例外が $($r.Error)" }
    if ($r.Held) { throw '押している印が残った' }
}

Test-Case '押していなければ、投げても離さない' {
    $r = Invoke-Body { throw '知らない手です' }
    if ($r.Released -ne 0) { throw "離した回数が $($r.Released)" }
}

# drive.ps1 が、この仕組みを使っていること（run の手順を包み、mdown・mup で印を立てて下ろす）
Test-Case 'drive.ps1 の run が、手順を Invoke-ReleasingLeft で包み、mdown・mup で印を付ける' {
    $text = [IO.File]::ReadAllText((Join-Path $scripts 'drive.ps1'))
    if ($text -notmatch "\. \(Join-Path \`$PSScriptRoot 'held-button\.ps1'\)") { throw 'held-button.ps1 を読み込んでいない' }
    if ($text -notmatch 'Invoke-ReleasingLeft') { throw 'run を Invoke-ReleasingLeft で包んでいない' }
    if ($text -notmatch "'mdown' \{[^}]*Set-LeftHeld \`$true") { throw 'mdown が印を立てていない' }
    if ($text -notmatch "'mup' \{[^}]*Set-LeftHeld \`$false") { throw 'mup が印を下ろしていない' }
}

if ($failed -gt 0) {
    Write-Output "落ちた: $failed 件"
    exit 1
}
Write-Output '全部通りました'
