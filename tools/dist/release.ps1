# 新しい版を配る（Electron 版の npm run release に合わせる）。
#   1. 置き場所と版の番号を確かめ、未コミットの変更が無いこと、fmt・clippy・test が通ることを確かめる。満たさなければ版を上げずに止める
#   2. apps/jade-gpui/Cargo.toml の版を上げる
#   3. dist.ps1 でインストーラーと zip を作る（途中でコミットやファイルが変わったら、置かずに止めて版の上げを戻す）
#   4. 置き場所へインストーラーと zip をコピーし、最後に Jade-latest.json（最新の版とインストーラーのファイル名）を書く。
#      Electron 版 1.x の Jade も同じ Jade-latest.json を読むので、置いたらすぐ、Electron 版の人も GPUI 版に入れ替わる
#
#   .\tools\dist\release.ps1 2.0.0      # 版を直接指定（最初の「Jade」としてのリリースは、必ず版を指定する）
#   .\tools\dist\release.ps1            # 2.0.0 → 2.0.1
#   .\tools\dist\release.ps1 minor      # 2.0.0 → 2.1.0
#   .\tools\dist\release.ps1 2.0.1 -Dir \\fileserver\share\test   # 置き場所をこの回だけ変える
param(
    [Parameter(Position = 0)]
    [string]$Bump = 'patch',
    [string]$Dir = ''
)
. (Join-Path $PSScriptRoot 'common.ps1')

function Get-NextVersion([string]$Current, [string]$How) {
    $p = $Current.Split('.') | ForEach-Object { [int]$_ }
    if ($How -in 'patch', 'minor', 'major' -and $p[0] -eq 0) {
        # 0.x は、まだ「Jade」として配っていない版。Electron 版 1.x と同じ Jade-latest.json を読むので、1.x より古い番号で配ると
        # Electron 版の人に届かず、GPUI 版が Electron 版 1.x を「新しい版」として入れてしまう。番号はユーザーが決める
        throw "最初の「Jade」としてのリリースです（今の版 $Current）。版を指定してください（例: release.ps1 2.0.0。Electron 版の最後の版より新しい番号）"
    }
    switch ($How) {
        'patch' { return "$($p[0]).$($p[1]).$($p[2] + 1)" }
        'minor' { return "$($p[0]).$($p[1] + 1).0" }
        'major' { return "$($p[0] + 1).0.0" }
    }
    if (-not (Test-VersionText $How)) { throw "版の指定が正しくありません: $How（patch・minor・major か、1.2.3 の形）" }
    if (Test-Newer $Current $How) { throw "指定した版（$How）が今の版（$Current）より古いです" }
    $How
}

function Get-Dirty { @(git -C $DistRoot status --porcelain) | Where-Object { $_ } }

# --- 1. 時間のかかるテストより先に、置き場所と版を確かめる ---
$Dir = Resolve-ShareDir $Dir
if (-not (Test-Path $Dir)) { throw "置き場所が開けません: $Dir（共有フォルダにつながっているか確かめてください）" }
$current = Get-CargoVersion
$version = Get-NextVersion $current $Bump
$latest = Read-Latest $Dir
if ($latest) {
    # 取り下げた版より古い番号で配ると、取り下げた版の人に知らされない（Electron 版の build/release.js の checkShare と同じ）
    foreach ($v in @($latest.version, $latest.withdrawn) | Where-Object { $_ }) {
        if (-not (Test-Newer $version $v)) { throw "新しい版（$version）が、置き場所の版（$v）より新しくありません。版を指定してください（例: release.ps1 $(Get-NextVersion $v 'patch')）" }
    }
}
$names = (Get-InstallerName $version), (Get-ZipName $version)
foreach ($n in $names) {
    if (Test-Path (Join-Path $Dir $n)) { throw "置き場所に $n がもうあります（取り下げた版を上書きしないため止めます）" }
}

$dirty = Get-Dirty
if ($dirty) { throw "未コミットの変更があります。コミットするか元に戻してから、もう一度実行してください:`n$($dirty -join "`n")" }
$head = git -C $DistRoot rev-parse HEAD

Write-Output "配る版: $version（今の版 $current）。置き場所: $Dir"
Push-Location $DistRoot
try {
    Invoke-Checked 'cargo fmt --all --check' { cargo fmt --all --check }
    # Invoke-Cargo は関数なので、引用符の無い -- は PowerShell が引数の終わりの印として消してしまう
    Invoke-Checked 'cargo clippy' { Invoke-Cargo clippy --workspace --all-targets '--' -D warnings }
    Invoke-Checked 'cargo test' { Invoke-Cargo test --workspace }
} finally { Pop-Location }

$dirty = Get-Dirty
if ($dirty) { throw "テストの間にファイルが変わりました（版は上げていません）:`n$($dirty -join "`n")" }
if ((git -C $DistRoot rev-parse HEAD) -ne $head) { throw 'テストの間にコミットが変わりました（版は上げていません）' }

# --- 2・3. 版を上げてインストーラーと zip を作る。失敗したら版の上げを戻す ---
if ($version -ne $current) { Set-CargoVersion $version }
try {
    & (Join-Path $PSScriptRoot 'dist.ps1') | Tee-Object -Variable lines | Out-Host
    $made = @(@($lines)[-2], @($lines)[-1])
    if ((git -C $DistRoot rev-parse HEAD) -ne $head) { throw 'インストーラーを作る間にコミットが変わりました' }
    # 版の上げで変わってよいのは Cargo.toml と Cargo.lock だけ
    $other = Get-Dirty | Where-Object { $_ -notmatch '^ M (apps/jade-gpui/Cargo\.toml|Cargo\.lock)$' }
    if ($other) { throw "インストーラーを作る間に、版の上げ以外のファイルが変わりました:`n$($other -join "`n")" }
} catch {
    git -C $DistRoot checkout -- apps/jade-gpui/Cargo.toml Cargo.lock
    Write-Output '置き場所には置かずに止め、版の上げを戻しました。target の dist にできたものは配りません'
    throw
}

# --- 4. インストーラーと zip を先に置き、最後に版の情報を書く（途中で止まっても、置いていない版を知らせないように）---
foreach ($f in $made) {
    $name = Split-Path $f -Leaf
    Copy-Item $f (Join-Path $Dir "$name.part")
    Move-Item (Join-Path $Dir "$name.part") (Join-Path $Dir $name)
    Write-Output "置きました: $(Join-Path $Dir $name)"
}
Write-Latest $Dir $version
Write-Output "$LatestName`: $version"
if ($version -ne $current) {
    Write-Output "上げた版をコミットしてください: git commit -am `"Jade $version を配る`""
}
