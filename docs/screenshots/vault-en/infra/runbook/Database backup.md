---
status: active
---
The production database is backed up every day at 2:00.

To restore, see [[Restore from backup]]. For the whole picture, see [[Release flow]]. #infra/db #runbook

> [!TIP] Check this first
> If the backup disk has less than **20 GB** free, delete old backups before you start.

## Steps

- [x] Check the free space
- [x] Take the backup
- [ ] Restore it on staging and check the data

```bash
pg_dump -h {{host=db01.example.com}} -U {{user}} {{db}} | gzip > /backup/{{db}}.sql.gz
```

| Environment | Host | Saved to | Days kept |
| --- | --- | --- | --- |
| Production | db01.example.com | /backup/prod | 30 |
| Staging | db02.example.com | /backup/stg | 7 |
