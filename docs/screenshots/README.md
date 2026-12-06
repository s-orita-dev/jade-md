# README のスクリーンショット

ルートの [README.md](../../README.md) に載せる画像と、その撮り方です。

| ファイル | 中身 |
|---|---|
| `memo-light.png` | 明るいテーマ（Light・窓枠）。コールアウト・チェックリスト・コードブロック・表 |
| `diagram-dark.png` | 暗いテーマ（Dark・窓枠）。Mermaid の図・数式・情報パネル |
| `vault/` | 撮るときに開く、サンプルの Vault。中身は作った例です |
| `ui-light.json`・`ui-dark.json` | 撮るときの設定（テーマ・窓の大きさ 1280×800・情報パネルの開閉） |
| `steps-light.txt`・`steps-dark.txt` | 撮る手順（`drive.ps1 run` に渡す） |

## 撮り直す

前提は、release 版（`cargo build --release -p jade-gpui`）があることです。`drive.ps1` は、サンプルの Vault を一時フォルダに写して開き、設定も一時フォルダに置きます。使い方は [.claude/skills/verify/SKILL.md](../../.claude/skills/verify/SKILL.md) にあります。

リポジトリのルートで、明るいテーマは次の順に実行します。

```powershell
powershell -NoProfile -File .claude\skills\verify\scripts\drive.ps1 launch -Vault docs\screenshots\vault -UiState docs\screenshots\ui-light.json
```

```powershell
powershell -NoProfile -File .claude\skills\verify\scripts\drive.ps1 run docs\screenshots\steps-light.txt
```

```powershell
powershell -NoProfile -File .claude\skills\verify\scripts\drive.ps1 stop
```

`launch` が「起動しました: PID …」と出したのを確かめてから、`run` を実行します。起動に失敗したまま `run` を実行すると、前に出ている別の窓にキーが入ることがあります。

暗いテーマは、`ui-dark.json` と `steps-dark.txt` に替えて同じ順に実行します。

`run` が出したパスの PNG（`.audit\verify\<時刻>\` の中）を、このフォルダの `memo-light.png`・`diagram-dark.png` に写します。画像は 1600×1000 です（表示の拡大率が 125% のとき）。
