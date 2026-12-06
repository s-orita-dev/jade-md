// 無作為のテスト（docs/parity-random.md）の乱数と、失敗した並びを縮める処理。
//   Electron 版は fast-check を使うが、jade-rs は外部の部品を足さない（crates/jade-core/examples/gen_vault.rs と同じ考え）。
//   乱数は決まった種から同じ列を出す SplitMix64。種を渡せば、同じ並びをやり直せる。

const MASK = (1n << 64n) - 1n;

// 種（数か、数の文字列）から乱数を作る
export function rng(seed) {
  let s = BigInt(seed) & MASK;
  const next = () => {
    s = (s + 0x9e3779b97f4a7c15n) & MASK;
    let z = s;
    z = ((z ^ (z >> 30n)) * 0xbf58476d1ce4e5b9n) & MASK;
    z = ((z ^ (z >> 27n)) * 0x94d049bb133111ebn) & MASK;
    return z ^ (z >> 31n);
  };
  // 0 以上 1 未満（上の 53 ビットを使う）
  const float = () => Number(next() >> 11n) / 2 ** 53;
  const int = (n) => Math.floor(float() * n);
  return {
    float,
    int,
    pick: (list) => list[int(list.length)],
    // 重み付きで選ぶ（[[重み, 値], ...]。Electron 版の soak の weighted と同じ）
    weighted(list) {
      const total = list.reduce((sum, [w]) => sum + w, 0);
      let r = float() * total;
      for (const [w, v] of list) if ((r -= w) < 0) return v;
      return list[list.length - 1][1];
    },
  };
}

// 種を決める。環境変数 name があればそれを使い、無ければ時刻から作る（失敗したら出すので、後からやり直せる）
export function seedFrom(name) {
  const given = process.env[name];
  if (given !== undefined && given !== '') {
    if (!/^\d+$/.test(given)) throw new Error(`${name} は 0 以上の整数にしてください: ${given}`);
    return Number(given);
  }
  return Date.now() % 1e9;
}

// 失敗する並び ops を短くする。fails(並び) が真なら、その並びでも失敗する。
//   半分・4 分の 1…と塊を小さくしながら、取り除いても失敗し続ける塊を取り除く（delta debugging の単純な形）。
//   tries 回試したら、そこまでで縮めるのをやめる（E2E では 1 回の試しが重いため）
export async function shrink(ops, fails, { tries = 200 } = {}) {
  let cur = ops;
  let used = 0;
  for (let size = Math.ceil(cur.length / 2); size >= 1; size = size === 1 ? 0 : Math.ceil(size / 2)) {
    let i = 0;
    while (i < cur.length && used < tries) {
      const next = [...cur.slice(0, i), ...cur.slice(i + size)];
      used++;
      if (next.length && (await fails(next))) cur = next;
      else i += size;
    }
    if (used >= tries) break;
  }
  return cur;
}
