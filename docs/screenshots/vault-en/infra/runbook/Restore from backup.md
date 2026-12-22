---
status: on-hold
---
Restore the backup from [[Database backup]] on staging. #infra/db #runbook

```bash
gunzip -c /backup/{{db}}.sql.gz | psql -h {{host=db02.example.com}} -U {{user}} {{db}}
```
