# glass-backdrop

GPUI 0.2.2 の窓で、Windows の背景の効果（すりガラス）が使えるかを確かめる、使い捨ての検証アプリ（T3）。

## 結果（2026-11-27）

**使える。** GPUI の `WindowBackgroundAppearance::Blurred` を使う。

白・黒・赤・青の縦縞の窓を後ろに置き、4 つの方式で窓を開いて、画面から撮った（`evidence/`）。地色は Electron 版の themes.css の Dark・Light のすりガラスの色（不透明度 .86 前後）。

| 方式 | 中身 | 結果 |
|---|---|---|
| `none` | `WindowBackgroundAppearance::Opaque` | 縞がぼけずにそのまま透ける。GPUI の窓は DirectComposition の premultiplied の swap chain なので、Opaque でも半透明の色の後ろが見える |
| `gpui` | `WindowBackgroundAppearance::Blurred`（GPUI が `SetWindowCompositionAttribute` で Acrylic にする） | 縞がぼけて透ける。窓が前面でなくても効く |
| `dwm` | Transparent ＋ `DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE = 3)`（Electron の `backgroundMaterial: 'acrylic'` と同じ） | 単色。呼び出しは成功する（`*.log`）が、窓が前面でないと OS が単色に戻す。撮影の窓は前面にできなかった |
| `mica` | 上と同じで値を 2（Mica） | 単色（同上。Mica は壁紙の色だけを使い、後ろの窓は透かさない） |

- 環境: Windows 11（10.0.26200）、gpui 0.2.2。撮影は DPI を認識させて、物理ピクセルで撮る
- 採用は `gpui`。Win32 を足さずに済み、前面でなくても効く。`dwm` は前面のときの見た目を確かめていない
- 分かったこと: すりガラスがオフのときは、地色をすべて不透明にする必要がある（`none` の結果）

## 動かす

```powershell
cargo build --release -p glass-backdrop
powershell -NoProfile -File spikes\glass-backdrop\shoot.ps1 -Exe "$PWD\target\release\glass-backdrop.exe" -Out "$PWD\spikes\glass-backdrop\evidence"
```

`shoot.ps1` は verify と同じ画面の鍵（`%TEMP%\jade-verify-screen.lock`）を取ってから動く。1 つの方式だけを見るときは `target\release\glass-backdrop.exe gpui light` のように起動する。
