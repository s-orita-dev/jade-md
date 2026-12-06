---
status: active
---
本番の DB のバックアップは、毎日 2:00 に取ります。

戻し方は [[リストアの手順]] に、全体の流れは [[デプロイの流れ]] にあります。 #infra/db #手順

> [!TIP] 先に確かめること
> 保存先の空きが **20GB** より少ないときは、古いバックアップを消してから始めます。

## 手順

- [x] 保存先の空きを確かめる
- [x] バックアップを取る
- [ ] 検証の環境に戻して、中身を確かめる

```bash
pg_dump -h {{host=db01.example.com}} -U {{user}} {{db}} | gzip > /backup/{{db}}.sql.gz
```

| 環境 | ホスト | 保存先 | 残す日数 |
| --- | --- | --- | --- |
| 本番 | db01.example.com | /backup/prod | 30 |
| 検証 | db02.example.com | /backup/stg | 7 |
