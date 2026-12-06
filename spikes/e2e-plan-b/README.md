# 試作 B: GPUI のテスト用の文脈で JadeApp を動かす（2026-11-29）

E2E の土台を決めるときに比べた案 B の試作です。結果と、案 A にした理由は `docs/e2e-design.md` にあります。

`spike_b.rs` は、ビルドに入っていません。動かすときは、`apps/jade-gpui/src/app/` に置き、`app/mod.rs` に `#[cfg(test)] mod spike_b;` を、`apps/jade-gpui/Cargo.toml` に `[dev-dependencies] gpui = { workspace = true, features = ["test-support"] }` を足し、`app/e2e/mod.rs` に枠を読む `spike_target`（`target_bounds(name).ok()` を返す、`#[cfg(test)]` の関数）を足してから、`cargo test -p jade-gpui spike_b -- --nocapture --test-threads=1` で回します。
