//! 決まった種から同じ列を出す乱数（SplitMix64）と、無作為のテストの回し方。
//!
//! 外部の crate（rand・proptest）を足さないために自前で持つ。試験用の Vault を作る `examples/gen_vault.rs` と、
//! 無作為のテスト（`docs/parity-random.md`。Electron 版の fast-check にあたる）が使う。
//! 無作為のテストは、失敗したら種を出す。環境変数 `JADE_RANDOM_SEED` にその種を、`JADE_RANDOM_RUNS` に 1 を渡すと、
//! 同じ 1 通りだけをやり直せる。`JADE_RANDOM_RUNS` を大きくすると、時間をかけて探せる。

/// SplitMix64 の乱数
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// 0 以上 n 未満（n は 1 以上）
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    /// 1/n の割合で真
    pub fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// 無作為のテストの種の並び。既定は `default_seed` から `default_runs` 通り。
/// 環境変数 `JADE_RANDOM_SEED`・`JADE_RANDOM_RUNS` があれば、そちらを使う（数でなければ panic して知らせる）
pub fn seeds(default_seed: u64, default_runs: u64) -> std::ops::Range<u64> {
    let env = |name: &str| {
        std::env::var(name).ok().filter(|v| !v.is_empty()).map(|v| {
            v.parse::<u64>()
                .unwrap_or_else(|_| panic!("{name} は 0 以上の整数にしてください: {v}"))
        })
    };
    let seed = env("JADE_RANDOM_SEED").unwrap_or(default_seed);
    let runs = env("JADE_RANDOM_RUNS").unwrap_or(default_runs);
    seed..seed.saturating_add(runs)
}

/// 種ごとに `check` を当てる。`check` が Err を返したら、種と説明を付けて panic する
/// （同じ種でやり直す方法も添える）
pub fn for_each_seed(
    default_seed: u64,
    default_runs: u64,
    mut check: impl FnMut(&mut Rng) -> Result<(), String>,
) {
    for seed in seeds(default_seed, default_runs) {
        if let Err(why) = check(&mut Rng::new(seed)) {
            panic!(
                "種 {seed} で約束が破れました（JADE_RANDOM_SEED={seed} JADE_RANDOM_RUNS=1 でやり直せる）:\n{why}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 同じ種なら同じ列になり_違う種なら違う列になる() {
        let take = |seed| {
            let mut r = Rng::new(seed);
            (0..8).map(|_| r.next_u64()).collect::<Vec<_>>()
        };
        assert_eq!(take(7), take(7));
        assert_ne!(take(7), take(8));
    }

    #[test]
    fn below_は範囲の中で_どの値も出る() {
        let mut r = Rng::new(1);
        let mut seen = [false; 5];
        for _ in 0..200 {
            let v = r.below(5);
            assert!(v < 5);
            seen[v] = true;
        }
        assert!(seen.iter().all(|&s| s));
    }

    #[test]
    // 種の数は、JADE_RANDOM_SEED を渡して回すと変わるので、文の後ろだけを見る
    #[should_panic(expected = "で約束が破れました（JADE_RANDOM_SEED=")]
    fn 破れたら種を出す() {
        for_each_seed(3, 10, |r| {
            let _ = r.next_u64();
            Err("わざと".into())
        });
    }
}
