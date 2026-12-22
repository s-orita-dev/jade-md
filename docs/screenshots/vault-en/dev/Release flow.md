---
status: active
---
From merging into main to going live. #dev/ci #runbook

## Flow

```mermaid
flowchart LR
  A[Merge to main] --> B[Test]
  B --> C{Passed?}
  C -- yes --> D[Staging]
  C -- no --> A
  D --> E[Production]
```

## How long it takes

The time for one release, $T$, is the sum of the test times $t_i$ plus the deploy time $d$.

$$
T = \sum_{i=1}^{n} t_i + d
$$

## Before you ship

- [x] Finish [[Database backup]]
- [ ] Try it on staging
