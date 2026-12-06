# drive.ps1 の run の mdown・mup で、左ボタンを押したまま残さない仕組み。
# ユーザーが同じ PC で作業しているので、押したまま残ると、ユーザーのマウスの動きがドラッグになる。
# mdown で印を立て、mup で下ろす。手順の途中で手が投げても、mup を書き忘れても、印が立っていれば離す。
# 離す手（Release）を引数で受けるのは、tools\test-drive-release.ps1 が実際のマウスを押さずに確かめるため。

$script:LeftHeld = $false

function Set-LeftHeld([bool]$held) { $script:LeftHeld = $held }

function Test-LeftHeld { $script:LeftHeld }

# Body（手順）を動かす。終わったときに押したままなら、離してからエラーにする（mup の書き忘れ）。
# Body が投げたときも、押したままなら離してから、その例外をそのまま外へ出す
function Invoke-ReleasingLeft([scriptblock]$Body, [scriptblock]$Release) {
    try {
        & $Body
        if ($script:LeftHeld) { throw 'mdown の後に mup がありません（左ボタンは離しました）' }
    } finally {
        if ($script:LeftHeld) {
            $script:LeftHeld = $false
            & $Release
        }
    }
}
