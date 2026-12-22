---
status: done
---
What caused the connection errors in November, and what we changed. #infra/db #review

## Cause

We hit the connection limit.

## What we changed

Connections now go through a pool. The steps are in [[Release flow]].
