# 配布の手順（社内の共有フォルダ）

GPUI 版は「Jade」という名前のまま、Electron 版 Jade と同じインストーラーの形で配ります。共有フォルダに `Jade-Setup-<版>.exe` と `Jade-latest.json` を置くと、Electron 版 1.x の利用者は、いつもの更新の操作で GPUI 版に入れ替わります。入れ替えた後は、GPUI 版も同じ形で次の版に入れ替わります。

- 配る物: インストーラー `Jade-Setup-<版>.exe`、zip `Jade-<版>-win.zip`、版の情報 `Jade-latest.json`。中の exe は `Jade.exe` です。
- 版の情報の形とファイル名は Electron 版と同じです。Electron 版 1.x と GPUI 版が同じ `Jade-latest.json` を読むので、版の番号は通しで上げます。GPUI 版は 2.0.0 以上で配ります。
- インストーラーと zip には、ライセンスのファイルを 2 つ入れます。`LICENSE.txt` は Jade 自身のライセンスです。`THIRD-PARTY-LICENSES.txt` は、`Jade.exe` に入っている第三者のソフトウェア（Rust のクレート、アイコン、Mermaid と KaTeX の部品）の一覧と、それぞれのライセンスの文です。`dist.ps1` が、`tools\third-party-licenses.mjs` で毎回作ります。知らないライセンスのクレートが増えると、関門 ① の道具のテストと `dist.ps1` が止まります。
- ビルドの名前は変えません。cargo の bin 名は `jade-gpui`、ビルドした exe は `target\release\jade-gpui.exe` のままです。E2E などの道具が、この名前に頼っているためです。配る物を作るときに `Jade.exe` にします。
- GPUI 版のデータは `%APPDATA%\jade-gpui` にあります。Electron 版のデータ（`%APPDATA%\Jade`）は、履歴と画像を除いて読むだけです。だから Electron 版に戻せます。

## インストーラーの作り方と、そう決めた理由

GPUI 版のインストーラーは、Electron 版 Jade と同じ版の electron-builder（26.15.3。`tools/dist/package.json` に固定。`tools\dist` に入っていなければ、`dist.ps1` が包む前に `npm ci` します）で作ります。`--prepackaged` に、`Jade.exe` とライセンスのファイル 2 つ（`LICENSE.txt`・`THIRD-PARTY-LICENSES.txt`）のフォルダを渡し、Electron 版の `package.json` の `build` の設定（`appId`・`productName`・`nsis`・`artifactName`）を写した `tools/dist/installer.json` を使います（`tools/dist/common.ps1` の `New-JadeInstaller`）。非公開の Electron 版のリポジトリが無くても（公開リポジトリの CI でも）作れます。写した値が Electron 版とずれたときは、Electron 版のある PC で、道具のテスト `tools/installer-config.test.mjs`（関門 ①）が落ちます。

| 案 | 中身 | 判断 |
|---|---|---|
| A. electron-builder の `--prepackaged` | Electron 版と同じテンプレート・同じ makensis（3.0.4.1）・同じ設定で、中身だけを GPUI 版にする | 採用。試作して 9 秒で作れた |
| B. 自前の NSIS スクリプトを makensis で作る | 同じ makensis で、登録・ショートカット・古い版の消し方を書き写す | 不採用。A のテンプレート（約 1,500 行）を写すことになり、写し違いが入れ替えの失敗になる |
| C. Rust で自前のインストーラーを書く | 登録・ショートカット・アンインストーラーを Rust で書く | 不採用。B と同じ写し違いの危険に加え、Electron 版のインストーラーが古い版として呼ぶアンインストーラーの引数（`/S /KEEP_APP_DATA --updated _?=`）も作り直すことになる |

A を選んだ理由は次のとおりです。

- 入れ替えで要るものが、作りから同じになります。インストール先、登録のキー（`appId` から作る GUID）、ショートカットの名前と AppUserModelID、アンインストーラーの名前と引数、動いている Jade の止め方が、今の利用者の PC に Electron 版が書いたものと一致します。
- GPUI 版から Electron 版に戻すときも、Electron 版のインストーラーは GPUI 版のアンインストーラーを、Electron 版のものと同じ引数で呼びます。同じテンプレートなので、そのまま動きます。
- 新しい道具を入れずに済みます。electron-builder・makensis・7-Zip は、Electron 版のリポジトリの `node_modules` と electron-builder のキャッシュに既にあります。

A の欠点は、GPUI 版を配るのに Electron 版のリポジトリ（`npm install` 済み）が要ることです。場所は、環境変数 `JADE_ELECTRON_REPO`、無ければ jade-rs を開いたフォルダの隣の `Jade` です。Electron 版に戻す版を作るのにも、そのリポジトリが要ります。

Electron 版の設定との違いは 2 つです。1 つ目に、動いている Jade の止め方を直す NSIS のスクリプト（`tools/dist/installer.nsh`。下の「Electron 版のインストーラーが書くもの」）を `nsis.include` で足します。2 つ目に、GPUI 版のインストーラーは、`resources\elevate.exe` を入れません（`packElevateHelper: false`）。electron-updater が全員向けのインストールで使うもので、Jade は利用者ごとに入れ、electron-updater も使いません。

## Electron 版のインストーラーが書くもの

electron-builder 26.15.3 の NSIS のテンプレート（`node_modules\app-builder-lib\templates\nsis\`）と、Electron 版の `package.json` の `build`（`appId: com.jcs.knowledgememo`、`productName: Jade`、`nsis: { oneClick: false, allowToChangeInstallationDirectory: true, perMachine: false }`）から読み取ったものです。GPUI 版のインストーラーも、同じものを書きます。試験用の別名（JadeTest）で、実物の値を `tools/dist/check.ps1` が確かめます。

GUID は `appId` から作る UUID v5 です（名前空間 `50e065bc-3134-11e6-9bab-38c9862bdaf3`。`NsisTarget.js`）。`com.jcs.knowledgememo` では `ef0271a9-89c1-58e5-aa6b-2c5aef586551` です。

| 書くもの | 場所と値 | 出典 |
|---|---|---|
| インストール先 | 既定は `%LOCALAPPDATA%\Programs\Jade`。はじめて入れるときにウィザードで変えられる。2 回目からは登録の `InstallLocation` を使う | `multiUser.nsh` |
| exe とアンインストーラー | インストール先の `Jade.exe` と `Uninstall Jade.exe`。GPUI 版は、ほかにライセンスのファイル 2 つ（`LICENSE.txt`・`THIRD-PARTY-LICENSES.txt`）。Electron 版はほかに Electron の実行ファイル一式（`resources\app.asar`・`locales\`・`*.dll` など） | `installSection.nsh`・`installer.nsh` |
| インストールの登録 | `HKCU\Software\<GUID>` に `InstallLocation`（インストール先）・`KeepShortcuts`（`true`）・`ShortcutName`（`Jade`） | `installer.nsh` の `registryAddInstallInfo` |
| アンインストールの登録 | `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\<GUID>` に `DisplayName`（`Jade <版>`）・`UninstallString`（`"<インストール先>\Uninstall Jade.exe" /currentuser`）・`QuietUninstallString`（同じものに ` /S`）・`DisplayVersion`・`DisplayIcon`（`<インストール先>\Jade.exe,0`）・`Publisher`（`package.json` の `author`）・`Comments`（`description`。GPUI 版は、日本語の Windows では同じ日本語、ほかは英語の `descriptionEn`）・`NoModify`・`NoRepair`・`EstimatedSize` | 同上 |
| スタートメニューのショートカット | `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Jade.lnk`。先は `<インストール先>\Jade.exe`、AppUserModelID は `com.jcs.knowledgememo` | `installer.nsh` の `addStartMenuLink` |
| デスクトップのショートカット | `%USERPROFILE%\Desktop\Jade.lnk`。中身はスタートメニューと同じ。`--no-desktop-shortcut` を付けると作らない | `addDesktopLink` |
| インストーラーの写し | `%LOCALAPPDATA%\jade-updater\installer.exe`。入れるたびに上書きする。アンインストールでは消えない | `installer.nsh` の `installApplicationFiles` |

インストーラーの動きは次のとおりです。

- **2 つ同時に動かない。** GUID の名前のミューテックスで、2 つ目のインストーラーを止める（`allowOnlyOneInstallerInstance.nsh`）。
- **動いている Jade を止める。** パスがインストール先で始まるプロセスを探す（PowerShell の `Get-CimInstance`。使えなければ `tasklist` で `Jade.exe`）。`--updated` のときは 0.3 秒待ってから探し、見つかれば 1 秒待って止める（`Stop-Process`、残れば強制）。止められなければ、静かに入れるときは入れずに終わる（`_CHECK_APP_RUNNING`）。この見方には、当たったプロセスが 1 つだけだと「動いていない」と判断する不具合がある（Windows PowerShell 5.1 で、`(Get-CimInstance ...).Count` が 1 つの CimInstance では空になる）。Electron 版はいつも複数のプロセスで動くので止まるが、1 つのプロセスで動く GPUI 版は止まらない。止まらないと古い版が動いたまま残り、`--force-run` で起こした新しい版は 2 つ目として終わる（`check.ps1` で見つけた）。そこで GPUI 版のインストーラーとアンインストーラーには、`@(...)` で包んで数える見方（`tools/dist/installer.nsh` の `customCheckAppRunning`）を足す。Electron 版に戻すとき、Electron 版のインストーラーは動いている GPUI 版を見落とすが、続けて GPUI 版のアンインストーラーを `/S` で呼び、そこで止まる。
- **古い版を消す。** アンインストールの登録の `UninstallString` から古いアンインストーラーを見つけ、一時フォルダへ写して `"old-uninstaller.exe" /S /KEEP_APP_DATA /currentuser --keep-shortcuts --updated _?=<インストール先>` で起こす。`--keep-shortcuts` は、登録の `KeepShortcuts` が `true` で、インストール先に exe があるときだけ付ける。失敗したら 1 秒おきに 5 回までやり直し、それでも駄目なら止める（終了コード 2。`installUtil.nsh` の `uninstallOldVersion`）。
- **古いアンインストーラーがすること。** `--updated` のときは、インストール先のファイルをすべて一時フォルダへ動かしてから消す。使用中のファイルが 1 つでもあれば、動かしたものを戻して止める（`uninstaller.nsh` の `un.atomicRMDir`）。`--keep-shortcuts` のときは、ショートカットと AppUserModelID の登録を残す。利用者のデータは、`--delete-app-data` を付けたときだけ消す（Jade は付けない）。最後に 2 つの登録のキーを消す。
- **新しい版を置く。** インストール先に中身を展開し、登録を書き直す。`--updated` で `KeepShortcuts` が `true` なら、ショートカットを作り直さない（利用者がデスクトップから消したショートカットも、作り直さない）。

引数の意味は次のとおりです。

| 引数 | 意味 |
|---|---|
| `/S` | ウィザードを出さない。前のインストール先（登録の `InstallLocation`）に入れる。はじめてなら既定の場所 |
| `--updated` | 更新として入れる。ショートカットを残し、古いアンインストーラーにも `--updated` を渡す。入れ終わってアプリを起こすときは、アプリに `--updated` を渡す |
| `--force-run` | `/S` のとき、入れ終わったらアプリを起こす。スタートメニューのショートカットを Explorer から開く（`common.nsh` の `StartApp`）ので、アプリはインストーラーの環境変数ではなく、ログオンしている人の環境で起きる |
| 引数なし | ウィザード（インストール先を選べる、利用者ごと）。最後の画面で起動を選べる |

AppUserModelID は、アプリの側では決めません。Electron 版（Electron 44.7.0）は Squirrel で入れたときだけ起動時に決め、窓にも付けません（試験用の Electron 版の窓の `PKEY_AppUserModel_ID` は空だった）。GPUI 版も決めていません。どちらも、ショートカットから起こされたときはショートカットの `com.jcs.knowledgememo` を受け取り、そうでないときは exe の場所から決まります。exe の場所は入れ替えても同じなので、タスクバーのピン留めはそのまま GPUI 版を起こし、同じように並びます。

## 置く人（リリースする人）

### 前提条件

- Rust（MSVC）と Windows SDK が入っている。Windows SDK の `rc.exe` が、exe にアイコンと版を埋め込みます。
- Electron 版 Jade のリポジトリがあり、`npm install` を済ませてある。インストーラーは、そこの electron-builder で作ります。
- 共有フォルダに書ける。使う人は、その共有フォルダを読める。

### 1. 置き場所を決める

置き場所を `tools/dist/release.local.json` に書きます。このファイルは Git に入れません。社内のサーバーの場所をリポジトリに書かないためです。

```json
{ "dir": "\\\\fileserver\\share\\Mytools" }
```

置き場所は Electron 版と同じフォルダにします。同じ `Jade-latest.json` を書き換えるので、別のフォルダに置くと Electron 版の利用者に届きません。

置き場所は、`-Dir`、環境変数 `JADE_RELEASE_DIR`、`tools/dist/release.local.json` の順に探します。環境変数の名前は Electron 版と同じです。作業ツリーで実行して `release.local.json` が無いときは、main を開いたフォルダのものを使います。

### 2. 最初の「Jade」としてのリリース

最初は、版の番号を必ず指定します。`apps/jade-gpui/Cargo.toml` の版は、まだ 0.1.0 だからです。`patch`・`minor`・`major` を渡すと止まります。番号は、置き場所の `Jade-latest.json` の版（Electron 版の最後の版）より新しくします。

```powershell
.\tools\dist\release.ps1 2.0.0
```

置いたときから、Electron 版の利用者は次の起動で GPUI 版を見つけ、手元に写し、Jade を終了したときか「今すぐ再起動」で入れ替わります。置く前に、下の「本物の名前で 1 回試す」を済ませます。

### 3. ふだんのリリース

```powershell
.\tools\dist\release.ps1            # 2.0.0 から 2.0.1 へ
.\tools\dist\release.ps1 minor      # 2.0.0 から 2.1.0 へ
.\tools\dist\release.ps1 2.1.0      # 版を直接指定する
.\tools\dist\release.ps1 -Dir \\fileserver\share\test   # 置き場所をこの回だけ変える
```

`release.ps1` は次のことをします。

1. 置き場所が開けること、新しい版が置き場所の版と取り下げた版より新しいこと、同じ版のインストーラーと zip がまだ無いことを確かめる。
2. 未コミットの変更が無いことを確かめる。
3. `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` を実行する。
4. `apps/jade-gpui/Cargo.toml` の版を上げる。
5. `tools/dist/dist.ps1` でインストーラーと zip を作る。exe の版が `Cargo.toml` の版と同じかも確かめる。
6. 置き場所へインストーラーと zip をコピーし、最後に `Jade-latest.json` を書く。

1 から 3 のどれかを満たさないと、版を上げずに止まります。テストを飛ばす方法はありません。5 で止まったときは、置き場所に置かずに、版の上げを戻します。

期待される結果:

- 置き場所に `Jade-Setup-<版>.exe`・`Jade-<版>-win.zip`・`Jade-latest.json` がある。
- `Jade-latest.json` の中身は次の形になる。Electron 版の `build/release.js` が書くものと同じ形です。

  ```json
  { "version": "2.0.1", "file": "Jade-Setup-2.0.1.exe", "date": "2026-12-01T03:00:00.000Z" }
  ```

- 最後に「上げた版をコミットしてください」と出る。`apps/jade-gpui/Cargo.toml` と `Cargo.lock` をコミットします。

置かずに作るだけのときは、`.\tools\dist\dist.ps1` を実行します。`target\dist\` にできます。版を指定するときは `-Version` を付けます（例: `.\tools\dist\dist.ps1 -Version 2.0.0`）。`Cargo.toml` の版と違うときは、今のコミットを `target\dist-check` で版を変えてビルドします。`Cargo.toml` は変えず、未コミットの変更は入りません。

置き場所には古い版も残ります。`Jade-latest.json` が指しているインストーラーと、戻す先にする版のインストーラーは消しません。

### 版の番号

版は `apps/jade-gpui/Cargo.toml` の `version` です。`major.minor.patch` の 3 つの数で書きます。比べ方は Electron 版と同じです（`apps/jade-gpui/src/update_check.rs` の `newer`）。

Electron 版と GPUI 版は、同じ `Jade-latest.json` の版の番号で入れ替わります。Electron 版 1.x は、GPUI 版の 2.x を新しい版として入れます。GPUI 版 2.x は、Electron 版の 2.x より新しい版（たとえば戻すために配った版）も、新しい版として入れます。

### 配った版に問題が見つかったら（取り下げ）

まだ入れ替えていない人に広がるのを止めます。前の版の番号で配り直しても、すでに入れ替えた人には知らされません。

前提条件:

- 戻す先の版のインストーラーが、置き場所に残っている。前の版は Electron 版（1.x）でもかまいません。

```powershell
.\tools\dist\withdraw.ps1 2.0.0
```

期待される結果:

- `Jade-latest.json を 2.0.1 から 2.0.0 に向け直しました` と出る。
- `Jade-latest.json` が `Jade-Setup-2.0.0.exe` を指し、`"withdrawn": "2.0.1"` が書き足される。
- まだ入れ替えていない人には、2.0.1 が知らされなくなる。2.0.1 のインストーラーは、調べるために残る。

次のときは、何も書き換えずに止まります。

- 戻す先のインストーラーが無い。
- 戻す先が、いま配っている版と同じか新しい。
- `Jade-latest.json` が無い、または壊れている。

続けて、直した版を、問題の版より新しい番号で `release.ps1` で配ります。`release.ps1` は、新しい版が取り下げた版より新しくないと止まります。

取り下げを取り消すときは、`Jade-latest.json` の `version` と `file` を、`withdrawn` に書いてある版に書き戻します。次に `withdrawn` の行を消します。Electron 版の `npm run withdraw` も、同じ形で書きます。

### 落ちた記録（errors.log の stack）から、関数の名前を引く

アプリが落ちると、使う人の PC の `%APPDATA%\jade-gpui\logs\errors.log` に、`kind` が `panic` の行が残ります。この行の `stack` に、落ちた所からの呼び出しの並びが入ります。配る exe には PDB（関数の名前の表）が入っていないので、並びは次のように番地だけになります。

```text
base=0x7ff7a22c0000 skip=0
0:     0x7ff7a370d2df - <unknown>
1:     0x7ff7a370d22a - <unknown>
```

番地から関数の名前を引くには、配った exe をビルドしたときの PDB が要ります。PDB は exe ごとに作られる別の物です。同じコミットからビルドし直した PDB は、exe と合わないので使えません。

前提条件:

- 配った版の exe（`Jade.exe`。インストーラーの中身か、zip の中身）と、そのビルドの PDB（`target\release\jade_gpui.pdb`）を、同じフォルダに置いてある。`tools\dist\dist.ps1` は、今は PDB を残しません。配るたびに、ビルドの直後に PDB を写して残してください（下の「残す案」）。
- `llvm-symbolizer.exe` がある。Visual Studio Build Tools の C++ を入れると、`C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\<版>\bin\Hostx64\x64` にあります。

手順:

1. `stack` の 1 行目の `base=` の値と、各行の番地を控えます。`skip=` は、先頭の飛ばした段の数です（名前が引けない記録では 0 です）。
2. 番地ごとに、`0x140000000 + 番地 − base` を計算します。`0x140000000` は、exe の決まった読み込み先です（`dumpbin /headers Jade.exe` の `image base`）。
3. `llvm-symbolizer` で引きます。

```powershell
$bin = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64'
$base = 0x7ff7a22c0000
$va = @(0x7ff7a370d2df, 0x7ff7a370d22a) | ForEach-Object { '0x{0:x}' -f (0x140000000 + $_ - $base) }
& "$bin\llvm-symbolizer.exe" --obj=Jade.exe --functions=linkage --demangle @va
```

期待される結果:

- 番地ごとに、関数の名前（`<jade_gpui::editor::Editor>::show_preview` など）が出る。
- 名前が `??` なら、PDB がその exe と合っていない。exe と同じビルドの PDB を使ってください。

確かめた形（2026-12-02）: release 版を、PDB を一時的によけて E2E の `core.panic` で落とし、番地だけの記録を作りました。PDB を戻してこの手順で引くと、`jade_gpui::app::e2e::areas::core::command` などの名前が出ました。

PDB を残す案（`tools\dist` は、配る人が回す道具なので、まだ変えていません）: `dist.ps1` が exe を作業用の場所に写す所（`Copy-Item $Exe $staged`）で、同じフォルダの `jade_gpui.pdb` も、`<target>\dist\pdb\Jade-<版>.pdb` に写します。PDB は配る物（インストーラー・zip）には入れません。PDB には、ビルドした PC のパス（人の名前を含む）が入るためです。

### Electron 版に戻す（GPUI 版に問題が出たとき）

GPUI 版をやめて Electron 版に戻すときは、Electron 版を、GPUI 版より新しい番号で配ります。GPUI 版の更新が、そのインストーラーを入れて Electron 版に戻ります。

前提条件:

- Electron 版のリポジトリで、戻す版をリリースできる（`npm run release` の関門を通る）。

手順:

1. まだ入れ替えていない人に広がるのを止める。`.\tools\dist\withdraw.ps1 1.1.0` で、Electron 版の最後の版に向け直します。
2. Electron 版のリポジトリで、GPUI 版のどの版より新しい番号でリリースする。たとえば GPUI 版の最後が 2.0.1 なら、`npm run release -- 2.0.2` です。Electron 版の `release.js` も、`Jade-latest.json` の `version` と `withdrawn` より新しいことを確かめます。

期待される結果:

- GPUI 版の人は、次の起動で「新しい版（2.0.2）を用意しました」と知らされ、終了したときか「今すぐ再起動」で Electron 版に入れ替わる。インストール先・ショートカット・登録は同じものを引き継ぐ。
- Electron 版の人（1.1.0 のまま）にも 2.0.2 が届く。
- 戻った Electron 版は、`%APPDATA%\Jade` のデータをそのまま使う。GPUI 版はそこを読むだけで、書くのは履歴（`history`）と貼り付けた画像（`images`）だけで、どちらも Electron 版と同じ形です。GPUI 版で変えた設定・お気に入り・下書きは `%APPDATA%\jade-gpui` にあり、Electron 版には入りません。

もう一度 GPUI 版に進めるときは、GPUI 版を Electron 版より新しい番号（たとえば 2.1.0）で配ります。

戻していた間に Electron 版で変えたものの多くは、もう一度 GPUI 版に進めても入りません。GPUI 版が Electron 版のデータを写すのは、`%APPDATA%\jade-gpui\ui-state.json` が無いときだけだからです（`migrate.rs` の `migrate`・`prefs.rs`）。戻す前に GPUI 版を使っていた人にはこのファイルが残っているので、GPUI 版は戻す前の状態で起きます。

- 入らないもの: 設定・タブ・最近開いたメモ・閉じたフォルダなど、「データの引き継ぎ」の表で「起動のときに 1 回写す」としたもの。
- Electron 版で作った未保存の下書きも入りません。消えはしませんが、`%APPDATA%\Jade\ui-state.json` に残るだけで、GPUI 版には出ません。GPUI 版に進める前に、Electron 版でメモを保存してもらいます。
- 入るもの: 開くフォルダとお気に入り。GPUI 版で一度も変えていなければ、GPUI 版は Electron 版のものを毎回読むためです。履歴と貼り付けた画像は、もともと同じフォルダを使います。

Electron 版の今のデータで写し直したい人は、「引き継ぎをやり直す」の手順で `ui-state.json` の名前を変えます。そのときは、GPUI 版で変えた設定・お気に入り・タブ・下書きが外れます。名前を変えたファイルには残ります。

## 使う人

### はじめて入れる

1. 共有フォルダの `Jade-Setup-<版>.exe` を起動する。
2. ウィザードで、インストール先を選ぶ（既定は `%LOCALAPPDATA%\Programs\Jade`）。管理者の権限は要りません。
3. 最後の画面で起動を選ぶか、スタートメニューの **Jade** から起動する。
4. 設定（Ctrl+,）の **情報** で、**更新の確認先** に共有フォルダ（`\\fileserver\share\Mytools`）を入れる。Electron 版を使っていた人は、Electron 版の設定を引き継ぐので要りません。

期待される結果: Jade の画面が出ます。スタートメニューとデスクトップに **Jade** のショートカットができます。

### 新しい版に入れ替わる

Jade は起動したときに、更新の確認先の `Jade-latest.json` を読みます。新しい版があれば、インストーラーを手元（`%APPDATA%\jade-gpui\updates`）に写し、画面の下に「新しい版（2.0.1）を用意しました。Jade を終了したときに入れ替わります」と **今すぐ再起動** を出します。

- **今すぐ再起動** を押すと、確かめてから、書いている途中のメモを書き終えて終わり、インストーラーを `/S --updated --force-run` で起こします。入れ終わると Jade が起動します。
- 押さなければ、Jade を終了したときに、インストーラーを `/S --updated` で起こします。次に起動したときは新しい版です。サインアウト・シャットダウンで終わったときは入れ替えません（次に終了したときに入れ替えます）。
- × でトレイに隠したときは、終了ではありません。トレイのアイコンを右クリックして **終了** を選んだときに入れ替わります。

期待される結果: 設定（Ctrl+,）の **情報** の版が、新しい版になります。設定・下書き・タブ・画面の状態は `%APPDATA%\jade-gpui` にあるので、入れ替えても残ります。

インストーラーで入れた Jade だけが、自分で入れ替わります（`Jade.exe` の隣に `Uninstall Jade.exe` があるかで見ます。Electron 版と同じ）。zip を展開して使っている人と、開発中にビルドした `jade-gpui.exe` は、「新しい版があります（2.0.0 → 2.0.1）。共有フォルダから入れ替えてください」と知らせるだけです。

### zip を展開して使う

インストーラーを使わない人は、`Jade-<版>-win.zip` を展開して `Jade.exe` を起動します。新しい版が出たら、Jade をトレイのメニューの **終了** で終わらせてから、新しい zip を同じ場所に展開して置き換えます。

前は GPUI 版の zip から exe を取り出して自分で差し替えていましたが、やめました。`Jade-latest.json` の `file` はインストーラーを指すので、zip の名前を別に約束する必要が出るためです。Electron 版の zip の人も、知らせるだけです。

### アンインストールする

設定の **アプリ** から **Jade** をアンインストールします。インストール先・ショートカット・登録が消えます。データ（`%APPDATA%\jade-gpui` と `%APPDATA%\Jade`）は残ります。

## Electron 版からの入れ替え

Electron 版 1.x の利用者は、次のように GPUI 版に入れ替わります。使う人の操作は、いつもの更新と同じです。

1. Electron 版が起動のときに `Jade-latest.json` を読み、`Jade-Setup-2.0.0.exe` を新しい版として手元に写す。
2. 利用者が Electron 版を終了するか **今すぐ再起動** を押すと、Electron 版がインストーラーを `/S --updated`（今すぐ再起動のときは `--force-run` も）で起こす。
3. インストーラーが Electron 版を止め、Electron 版のアンインストーラーでファイルを消し、同じインストール先に `Jade.exe` を置く。ショートカットと登録は同じ名前・同じキーで引き継ぐ。
4. GPUI 版がはじめて起動したとき、Electron 版のデータ（`%APPDATA%\Jade`）を引き継ぐ。

### データの引き継ぎ

GPUI 版をはじめて起動すると、Electron 版のデータ（`%APPDATA%\Jade`）を引き継ぎます。使う人の操作は要りません。

前提条件:

- `%APPDATA%\jade-gpui\ui-state.json` が無い。はじめての起動なら無い。Electron 版は終わるときに下書きとタブを書くので、入れ替えの流れ（Electron 版を終わらせてから入れる）なら最後の分まで引き継ぎます。

GPUI 版は起動の最初に、`%APPDATA%\jade-gpui\ui-state.json` があるかを見ます（`apps/jade-gpui/src/migrate.rs`）。

- 無くて、Electron 版の `ui-state.json` か `window.json` があれば、下の表の「起動のときに 1 回写す」の項目を写して `%APPDATA%\jade-gpui\ui-state.json` を書きます。
- あれば、何もしません。2 回目からの起動では写しません。何度起動しても同じ結果になります。
- Electron 版のファイルは読むだけです。書き換えません。Electron 版に戻しても、前と同じに使えます。
- Electron 版のファイルが壊れている・項目が無い・古い形のときは、読めた項目だけを写します。読めない項目は GPUI 版の既定の値になります。

期待される結果: GPUI 版の画面に、Electron 版で開いていたフォルダ・お気に入り・タブ・未保存の下書き・設定が出ます。下書きは「前回の未保存の編集内容を復元しました」と知らせます。

出典は Electron 版の `renderer/state.js`（`ui`）・`main/store.js`・`renderer/nav.js`・`renderer/drafts.js`・`renderer/favorites.js`・`main/window.js` です。

| Electron 版のデータ | GPUI 版での扱い |
|---|---|
| 開くフォルダ（`roots.json`） | GPUI 版でフォルダを足す・外すまでは、Electron 版の `roots.json` を毎回読む（`roots.rs`）。変えた後は GPUI 版の ui-state.json に持つ |
| お気に入り（`ui-state.json` の `favorites`） | GPUI 版でお気に入りを変えるまでは、Electron 版のものを毎回読む（`roots.rs` の `jade_favorites`）。変えた後は GPUI 版に持つ |
| 設定（`prefs`） | GPUI 版に設定が無いとき 1 回写す（`prefs.rs`）。GPUI 版が使っていない項目（Electron 版だけの設定）も、そのまま持つ。写した後は別々に持つ |
| 変更の履歴（`history`） | 写さない。GPUI 版も同じフォルダ `%APPDATA%\Jade\history` に書き、どちらの「履歴」からも見える |
| 貼り付けた画像の一時置き場（`images`） | 写さない。GPUI 版も同じフォルダ `%APPDATA%\Jade\images` を使う |
| タブ（`panes[].tabs`。古い形は `tabs`） | 起動のときに 1 回写す。左のペインのタブ、分割していたときは右のペインのタブ。ヘルプ・拡張機能のタブは捨てる。未保存の新しいメモのタブは、下書きとして戻る |
| ピン留め・閲覧専用（`panes[].pinned`・`locked`） | 起動のときに 1 回写す |
| 操作していたペイン・出していたタブ（`activePane`・`panes[].active`） | 起動のときに 1 回写す。出していたタブは、最近開いたメモの先頭に置く（GPUI 版は起動のときにそのメモを開く） |
| ペインの幅（`paneRatio`） | 起動のときに 1 回写す |
| 未保存の下書き（`drafts`） | 起動のときに 1 回写す。本文と、編集を始めた時点の更新日時を写す。元のファイルが見つからない下書き（`orphan`）は、元のパスで写す（GPUI 版は新しいメモとして戻し、元のパスを知らせる） |
| 新しいメモの下書きのタイトル（`drafts[].title`） | 本文の 1 行目に `# タイトル` として足す。GPUI 版は本文の 1 行目から名前を決めるため。1 行目が既に同じなら足さない |
| 最近開いたメモ（`recent`）・最近使ったコマンド（`recentCommands`） | 起動のときに 1 回写す |
| 閉じたフォルダ（`collapsed`）・閉じたタグ（`tagClosed`）・隠したフォルダ（`hiddenFolders`） | 起動のときに 1 回写す |
| 一覧の並び順（`sortKey`）・サイドバー（`sidebarOpen`）・情報パネル（`infoOpen`） | 起動のときに 1 回写す |
| 変数付きコピーで入れた値（`varValues`） | 起動のときに 1 回写す。パスワードなどの変数は Electron 版も覚えていない |
| 窓の位置と大きさ（`window.json`） | 起動のときに 1 回写す。小さすぎる大きさ・どの画面にも入らない位置は使わず、既定の大きさで真ん中に開く |
| 既存のメモの下書きで変えたタイトル（未保存の名前の変更）・テンプレートから作った新しいメモの frontmatter（`drafts[].meta`） | 写さない。GPUI 版の下書きは本文だけを持つため。本文は失わない |
| サイドバーの欄の開閉（`favoritesOpen`・`tagPaneOpen`・`statusPaneOpen`）・サイドバーの幅（`sidebarWidth`）・欄の高さ（`sidePaneHeights` の `fav`・`status`・`tag`） | 起動のときに 1 回写す（`migrate.rs`）。使うのは `favoritesOpen` と `sidebarWidth` だけ。ほかは、サイドバーを 1 本の一覧にした（2026-12-22。R223）ので使わず、値だけを残す |
| 情報パネルの欄の開閉（`infoFolded`） | 写さない。GPUI 版はまだ覚えていない |
| 本文の倍率（`zoom`） | 起動のときに 1 回写す |
| 共有モードの倍率（`shareZoom`） | 写さない。GPUI 版は共有モードの倍率を覚えない |
| 一覧の読み込みのキャッシュ（`cache`）・ログ（`logs`）・Chromium のデータ（`Cache`・`Local Storage` など） | 写さない。キャッシュは GPUI 版が `%APPDATA%\jade-gpui\cache` に作り直す |
| `themes` フォルダ | 写さない。今の Electron 版のコードは読んでいない（前の版の残り） |

### 引き継ぎをやり直す（ロールバック）

GPUI 版を終わらせてから `%APPDATA%\jade-gpui\ui-state.json` の名前を変え、GPUI 版を起動します。Electron 版の今のデータで、もう一度写します。GPUI 版で変えた設定・お気に入り・下書きは、そのファイルと一緒に外れます。

```powershell
Rename-Item "$env:APPDATA\jade-gpui\ui-state.json" ui-state.json.bak
```

## 警告が出たとき

インストーラーと exe には、まだ署名をしていません。Electron 版も同じです。

- 共有フォルダから直接起動すると、普通は警告は出ません。スマートスクリーンは、インターネットから受け取ったファイルにだけ出ます。
- Teams・メール・ブラウザで受け取ったインストーラーには出ます。**詳細情報** を押してから **実行** を押すと起動できます。共有フォルダから起動してもらうほうが確実です。
- `\\192.0.2.1\…` のような IP アドレスや、点を含むサーバー名で開くと、「セキュリティの警告」が出ることがあります。対処は Electron 版の [docs/distribution.md](../../Jade/docs/distribution.md) の「警告が出たとき」と同じです。

## 署名（証明書が用意できたら）

コード署名の証明書（`.pfx`）があれば、環境変数を設定してからリリースします。環境変数の名前は Electron 版と同じです。

```powershell
$env:CSC_LINK = 'C:\certs\company-codesign.pfx'
$env:CSC_KEY_PASSWORD = '（証明書のパスワード）'
.\tools\dist\release.ps1
```

- `dist.ps1` が、包む前の `Jade.exe` に Windows SDK の `signtool.exe` で署名します。タイムスタンプのサーバーは `http://timestamp.digicert.com` です（electron-builder の既定と同じ。変えるときは環境変数 `JADE_SIGN_TIMESTAMP`）。
- インストーラーとアンインストーラーには、electron-builder が同じ環境変数で署名します。
- 証明書が無ければ、署名せずに作ります。
- パスワードは、リポジトリやメモに書かないでください。

情シスに確認することは、Electron 版の [docs/distribution.md](../../Jade/docs/distribution.md) の「情シスに確認すること」と同じです。

## CI で作って署名する（SignPath Foundation）

公開リポジトリ（s-orita-dev/jade-md）の GitHub Actions（`.github/workflows/release.yml`）で、インストーラーと zip を作り、SignPath Foundation の無料のコード署名で署名します。SignPath の条件は、公開のソースから確かめられる自動ビルドです。手で動かします（Actions の Run workflow。push では走りません）。入力 `tag` を入れると、署名した物を付けた下書きのリリースを作ります（公開は、中身を見てから人がします）。

`dist.ps1` は、署名を外のステップに任せられるよう、2 段に分けて使えます（何も付けなければ、これまでと同じ 1 回です）。

```powershell
.\tools\dist\dist.ps1 -StageOnly -OutDir D:\out                       # ビルドして stage（Jade.exe とライセンスのファイル 2 つ）を作り、パスを出して終わる
# ここで stage の Jade.exe に署名する（SignPath）
.\tools\dist\dist.ps1 -FromStage D:\out\stage-Jade-2.0.0 -OutDir D:\out  # ビルドせず、その stage の版を確かめて包む。署名はしない（済んでいる前提）
# ここで Jade-Setup-2.0.0.exe に署名する（SignPath）。zip の中の Jade.exe は署名済み
```

`CSC_LINK` を指定したときの `signtool` での署名は、stage を作るところ（何も付けない回と `-StageOnly`）で行い、`-FromStage` では行いません。

ワークフローの流れ: ビルド → stage → 署名（artifact-configuration `exe`）→ `-FromStage` で包む → 署名（artifact-configuration `installer`）→ artifact に上げる → 下書きのリリース。SignPath の段は、リポジトリの変数 `SIGNPATH_ORGANIZATION_ID` が入っているときだけ走ります（入っていなければ、署名せずに作ります。承認の前に CI のビルドを確かめられます）。

SignPath と GitHub 側で用意するもの（承認の後）:

- Secret `SIGNPATH_API_TOKEN`。変数 `SIGNPATH_ORGANIZATION_ID`、（既定の `release-signing` と違うときは）`SIGNPATH_POLICY_SLUG`。
- SignPath のプロジェクト `jade`（project-slug）に、artifact-configuration `exe`（stage の zip の中の `Jade.exe` に署名）と `installer`（`Jade-Setup-<版>.exe` に署名）を作る。中身は `tools/dist/signpath/exe.xml`・`installer.xml` をそのまま貼る。GitHub のリポジトリとワークフローを、信頼するビルドとして登録する。
  - SignPath Foundation の条件で、署名する物には製品名（`Jade`）と版の制限を付けています。版は、ワークフローが `parameters` で Cargo.toml の版を渡します。製品名・ファイル名・版の渡し方がワークフローや中身（`apps/jade-gpui/build.rs`・`tools/dist/installer.json`）とずれると、道具のテスト `tools/signpath-config.test.mjs`（関門 ①）が落ちます。
  - SignPath は NSIS の中には入れません。インストーラーの中の `Jade.exe` は 1 回目の署名で署名済みの物ですが、electron-builder が作るアンインストーラー（`Uninstall Jade.exe`）は、署名の設定（CSC_LINK）が無いと electron-builder が署名しないので、署名の無いまま入ります（2026-12-13 時点。インストーラーを開いて確かめてはいない）。
- 署名したときは、できたインストーラーの署名が Valid かを、ワークフローが確かめます。

## 配り方を確かめる

`tools/dist/check.ps1` は、入れ替えの流れを、一時フォルダと試験用の別名（製品名 `JadeTest`、appId `com.jcs.knowledgememo.test`）だけで通して確かめます。

- 本物の Jade（インストール先・登録・ショートカット・`%APPDATA%\Jade`）と本物の共有フォルダには、読むのも書くのもしません。
- 窓を画面に出しません。インストーラーもアプリも、Windows の別のデスクトップで動かします（`tools/dist/hidden-desktop.ps1`）。JADE_E2E=1 と違い、アプリはふだんの作りのまま動くので、更新の確認と入れ替えも通ります。
- `--force-run` で起こされるアプリは、Explorer から、ユーザーの画面と本物の `%APPDATA%` で起きます（インストーラーを別のデスクトップで動かしても同じ）。そこで、はじめて入れた直後に試験用のスタートメニューのショートカットの先と AppUserModelID を確かめてから、先を「起こされた引数を書いて終わる exe」に向け、確かめの終わりまでそのままにします。入れ替えた後は、ショートカットのバイト列が変わっていないこと（作り直していないこと）を見ます。GPUI 版の起動は、`check.ps1` が別のデスクトップで起こして確かめます。
- Electron 版の役は、Electron 版と同じ Electron（`node_modules\electron\dist`）と同じ electron-builder の設定で作り、中のアプリだけを「起動の記録を残して終わる」もの（`tools/dist/electron-role/main.js`）にします。Electron 版の更新の判断は、Electron 版の `main/updates.js` を node で動かして決めます（`tools/dist/electron-update.js`）。
- 試験用の物は、最後に消して、残っていないことを確かめます（`tools/dist/jadetest.ps1` の `Get-TestLeftovers`）。

前提条件:

- 変更をコミットしてある。`check.ps1` は、今のコミットを `target\dist-check\src` に取り出して、版を 2.0.0 と 2.0.1 に変えてビルドします。この作業ツリーの版は上げません。
- Electron 版のリポジトリに `npm install` を済ませてある。

```powershell
.\tools\dist\check.ps1
```

初回は GPUI 版のビルドに 10 分ほど、Electron 版の役のインストーラー 2 つに 3 分ほどかかります。GPUI 版のビルドは `target\dist-check` に残すので、2 回目からは変わった所だけを作り直します。

確かめること（版の役は、Electron 版 1.1.0 → GPUI 版 2.0.0 → GPUI 版 2.0.1 → Electron 版 2.0.2）:

1. 古い版の役（Electron 版 1.1.0）を静かに入れる。
2. Electron 版の更新の判断で GPUI 版 2.0.0 を見つけ、同じ引数で入れる（`--force-run` あり・なし）。インストール先・登録・ショートカット・アンインストーラー、Electron 版のファイルが残っていないこと、GPUI 版が起動すること、古い版の役のデータを引き継ぐことを見る。
3. GPUI 版 2.0.0 から 2.0.1 へ、終了のときに入れ替える。動いている GPUI 版を、`--force-run` のインストーラーで入れ替える。
4. GPUI 版 2.0.1 から Electron 版 2.0.2 へ戻す。Electron 版のデータがそのまま残っていることを見る。
5. アンインストールする（GPUI 版と Electron 版のアンインストーラー）。データは残る。GPUI 版のアンインストーラーは、動いている GPUI 版を止める（Electron 版に戻すときの止まり方）。
6. 壊れた場合（インストーラーが途中で止まった・`Jade-latest.json` が壊れている・ファイル名が形に合わない・共有フォルダに届かない）に、動いている版が使えなくならないことを見る。

期待される結果: 最後に「すべて通った」と出ます。1 つでも通らなければ、通らなかった項目を出して終了コード 1 で終わります。`.audit\dist-check\<時刻>\` に、最後の `Jade-latest.json` と状態の JSON を残します。

`-Keep` を付けると、一時フォルダ（データ・共有フォルダの代わり）を残します。試験用の登録・インストール先・ショートカットは、付けても消します。

### 残った物を消す

途中で止まって試験用の物が残ったときは、次で消します。`check.ps1` も、始めるときに残りを見つけたら消します。

```powershell
. .\tools\dist\jadetest.ps1; Remove-TestInstall; Get-TestLeftovers
```

期待される結果: `Get-TestLeftovers` が何も出しません。

## 本物の名前で 1 回試す（共有フォルダに置く前）

`check.ps1` は試験用の別名で通します。本物の名前（Jade）での入れ替えと、画面に出る確かめは、Electron 版 Jade が入っている PC で 1 回試します。共有フォルダには置きません。一時のフォルダを「更新の確認先」にして試します。

試す形は 2 つあります。A は利用者と同じ「更新」の形、B はインストーラーを直接実行する形です。どちらか 1 つ、または A を試したあと戻してから B を試します。

### 前提条件

- 今の Jade（Electron 版 1.x）が、インストーラーで入っている。インストール先に `Uninstall Jade.exe` がある（無ければ zip を展開した Jade で、A では入れ替わらない）。
- 戻すための Electron 版のインストーラー（今の版の `Jade-Setup-1.1.0.exe`）が手元にある。共有フォルダか、Electron 版のリポジトリの `dist\` にあります。
- Jade の終わらせ方: トレイの Jade のアイコンを右クリックし、**終了** を選ぶ。× で閉じるとトレイに隠れるだけのことがあります。タスクマネージャーに **Jade** が残っていなければ終わっています。

### 1. 試すインストーラーを作る（開発の PC）

jade-rs のルートで実行します。版は上げず、コミットもしません。

```powershell
.\tools\dist\dist.ps1 -Version 2.0.0 -PlaceIn C:\JadeUpdateTest
```

期待される結果: `C:\JadeUpdateTest` に `Jade-Setup-2.0.0.exe` と `Jade-latest.json` ができる。`-PlaceIn` に共有フォルダ（`release.ps1` の置き場所）を渡すと、作る前に止まります。

`C:\JadeUpdateTest` を、試す PC の同じ場所（例: `C:\JadeUpdateTest`）に写します。

### 2. 試す前に控える（試す PC）

Jade を終わらせてから、PowerShell で実行します。

```powershell
$bk = "$env:USERPROFILE\Desktop\jade-backup-$(Get-Date -Format yyyyMMdd-HHmm)"
New-Item -ItemType Directory $bk | Out-Null
Copy-Item "$env:APPDATA\Jade" "$bk\Jade" -Recurse
if (Test-Path "$env:APPDATA\jade-gpui") { Copy-Item "$env:APPDATA\jade-gpui" "$bk\jade-gpui" -Recurse }
(Get-ItemProperty 'HKCU:\Software\ef0271a9-89c1-58e5-aa6b-2c5aef586551').InstallLocation | Set-Content "$bk\install-location.txt"
Get-ChildItem (Get-Content "$bk\install-location.txt") | Select-Object Name | Out-File "$bk\install-files.txt"
```

期待される結果: デスクトップの `jade-backup-<日時>` に、`Jade`（Electron 版のデータ）、あれば `jade-gpui`、`install-location.txt`（インストール先。ふつうは `%LOCALAPPDATA%\Programs\Jade`）、`install-files.txt`（今のインストール先の中身）がある。

ほかに、Jade の設定（Ctrl+,）の **情報** で、今の版と **更新の確認先** を控えます。試した後に戻します。

### 3-A. 更新の形で試す（利用者と同じ）

1. Jade（Electron 版）を起動する。
2. 設定の **情報** の **更新の確認先** を `C:\JadeUpdateTest` にする。
3. 同じ画面の **更新を確認** を押す。
4. 画面の下に「新しい版（2.0.0）を用意しました。Jade を終了したときに入れ替わります」と **今すぐ再起動** が出たら、**今すぐ再起動** を押す。押さずに Jade を終了しても入れ替わります（次は自分で起動します）。

期待される結果: Jade がいったん消え、10〜30 秒ほどで GPUI 版の Jade が起動する。

### 3-B. インストーラーを直接実行して試す

1. Jade を終わらせる。
2. `C:\JadeUpdateTest\Jade-Setup-2.0.0.exe` をダブルクリックする。
3. ウィザードのインストール先が、控えたインストール先になっていることを確かめて進める。
4. 最後の画面で起動を選ぶ。

期待される結果: GPUI 版の Jade が起動する。ウィザードで入れると、ショートカットは作り直されます（デスクトップのショートカットを消していた人にも、また作られる）。利用者の更新と同じ動きを見たいときは、ウィザードの代わりに次を実行します。

```powershell
& C:\JadeUpdateTest\Jade-Setup-2.0.0.exe /S --updated --force-run
```

### 4. 入れ替わったかを見る

- 設定の **情報** の版が `Jade 2.0.0` になっている。
- インストール先（控えた `install-location.txt` の場所）が、`Jade.exe`・`Uninstall Jade.exe`・`LICENSE.txt`・`THIRD-PARTY-LICENSES.txt` の 4 つだけになっている。Electron 版の `resources`・`locales`・`*.dll` が無い。
- Windows の設定の **アプリ** の一覧に **Jade 2.0.0** がある（Jade が 2 つ並んでいない）。
- タスクマネージャーの **Jade** が 1 つのプロセスになっている（Electron 版はいくつものプロセスで動く）。
- スタートメニューの **Jade**、デスクトップのショートカット、タスクバーのピン留めから GPUI 版が起動し、タスクバーでピン留めのアイコンにまとまる。
- Electron 版で開いていたフォルダ・お気に入り・タブ・未保存の下書き・設定が出ている。
- `%APPDATA%\jade-gpui\ui-state.json` ができている。`%APPDATA%\Jade` は、履歴（`history`）のほかは控えと同じ。

試し終わったら、GPUI 版の設定の **情報** の **更新の確認先** を、控えた元の値（本物の共有フォルダ）に戻します。GPUI 版は、はじめての起動で Electron 版の設定を写すので、`C:\JadeUpdateTest` を指したままになっています。本物の共有フォルダの `Jade-latest.json` は 1.1.0 なので、戻しても GPUI 版は入れ替わりません。

### 5. うまくいかなかったときに戻す

Electron 版のインストーラーで入れ直します。データ（`%APPDATA%\Jade` と `%APPDATA%\jade-gpui`）は消えません。

1. Jade（GPUI 版）を終わらせる。起動しないときや固まったときは、タスクマネージャーで **Jade** と **Jade-Setup-2.0.0** を終わらせる。
2. `Jade-Setup-1.1.0.exe` をダブルクリックし、同じインストール先に入れる。番号が古くても入ります。インストーラーが GPUI 版を止めて消し、Electron 版を入れます。
3. Jade（Electron 版）を起動し、設定の **情報** の版が 1.1.0 であることを確かめる。
4. **更新の確認先** を、控えた元の値に戻す。`C:\JadeUpdateTest` を指したままだと、また 2.0.0 に入れ替わります。
5. 同じ画面の **更新を確認** を押し、最新だと出ることを確かめる。このとき Electron 版は、3-A で写した試しのインストーラー（`%APPDATA%\Jade\updates\Jade-Setup-2.0.0.exe`）を消します。消さずに残すと、本番の 2.0.0 が届いたときに、同じ名前で大きさが同じなら、写し直さずに試しのものを使います。`Test-Path "$env:APPDATA\Jade\updates"` が `False` になれば消えています。
6. `C:\JadeUpdateTest` を消す。
7. `%APPDATA%\jade-gpui` の扱いを決める（下）。

期待される結果: 試す前と同じ Electron 版で、前のデータがそのまま使える。

戻しても、試したときの GPUI 版のデータ `%APPDATA%\jade-gpui` は残ります。中身は `ui-state.json`（設定・タブ・下書き）、更新の写し（`updates`）、一覧のキャッシュ（`cache`）です。本番で 2.0.0 が届いたときの動きは、これを残すかどうかで変わります。

| `%APPDATA%\jade-gpui` | 本番で 2.0.0 が届いたときの動き |
|---|---|
| 名前を変えて外す（勧める） | はじめての起動と同じく、Electron 版の今のデータ（試した後に変えた設定・タブ・未保存の下書きも）を写して始まる。試したときに GPUI 版で変えたものは入らない |
| 残す | 写さずに、試したときの状態で起きる。試した後に Electron 版で変えたもの（未保存の下書きも）は入らない。GPUI 版の **更新の確認先** が `C:\JadeUpdateTest` のままだと、確認先が見つからない知らせが出て、次の版にも入れ替わらない |

外すときは、Jade を終わらせてから実行します。

```powershell
Rename-Item "$env:APPDATA\jade-gpui" jade-gpui.after-test
```

期待される結果: `Test-Path "$env:APPDATA\jade-gpui"` が `False` になる。本番で 2.0.0 に入れ替わった後に、`%APPDATA%\jade-gpui\ui-state.json` が新しくでき、Electron 版で最後に開いていたタブと下書きが出る。

残すのは、試しの後に Electron 版をほとんど使わず、GPUI 版で変えた設定を持ち越したいときだけにします。その場合は、戻す前（手順 1 の前）に、GPUI 版の設定の **情報** で **更新の確認先** を元の値に戻しておきます。本番で入れ替わった後に、同じ画面で **更新の確認先** が元の値になっていて、**更新を確認** で最新だと出ることを確かめます。

戻さずに試しの 2.0.0 を使い続けるときは、4 の最後のとおり確認先を戻します。本番の 2.0.0 とは版の番号が同じなので、その PC は本番の 2.0.0 に入れ替わりません。試しと本番のコミットが違うときは、本番の `Jade-Setup-2.0.0.exe` を「3-B」の形で直接実行して入れ替えます。

データがおかしいときだけ、Jade を終わらせてから控えに戻します。

```powershell
$bk = '<控えたフォルダ>'
Rename-Item "$env:APPDATA\Jade" "Jade.after-test"
Copy-Item "$bk\Jade" "$env:APPDATA\Jade" -Recurse
```

`check.ps1` は、2 つの戻し方（GPUI 版の更新で上の版の Electron 版に戻す・動いている GPUI 版の上に Electron 版を直接入れ直す）を、試験用の別名で確かめています。

### ほかに画面で確かめること

`check.ps1` が押せない・見られないものです。切り替えの後に、余裕があれば確かめます。

1. GPUI 版で **今すぐ再起動** を押し、次の版に入れ替わって起動する。
2. はじめて入れる人の流れ（Jade が入っていない PC で、ウィザードでインストール先を選んで入れる）。
3. 設定の **アプリ** からアンインストールする。データが残る。
