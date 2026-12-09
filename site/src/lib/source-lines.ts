// 元の文字の 1 行を、折り方と色の付いたかたまりに分ける（ビルドの時と、ブラウザーの端末の窓の部品の両方で使う。ファイルは読まない）
/**
 * 1 行を、折り方と色の付いたかたまりに分けた物。
 *   nb … 途中で折らない語（タグ「#infra/db」、コマンドの「-h 値」「-U 値」。site/design/b.html 28〜29 行・8 回目の審査）
 *   k  … Jade が見た目に変える記号（見出しの #、チェックリストの - [x]、コードブロックの ```、変数の {{…}}、数式の $、
 *        前付けの ---、コールアウトの > [!TIP] と >、リンクの [[ ]]、太字の **）。元の文字の枠でだけ色を付ける
 */
export interface Piece {
  text: string
  k?: boolean
}
export interface Unit {
  pieces: Piece[]
  nb?: boolean
}

// 「#」の後ろに空白でも # でもない字が要るので、行の頭の「## 」は拾わない
const NOWRAP = /-[A-Za-z] \S+|#[^\s#]+/g
const HEAD = /^(?:#{1,6}(?= )|- \[[ x]\](?= )|```|\$\$$|---$|> \[![A-Z]+\]|>(?= ))/
const INLINE = /(\{\{[^{}]+\}\}|\$|\[\[|\]\]|\*\*)/
const VARIABLE = /\{\{([^{}=:|]+)(?:=[^{}]*)?\}\}/g

/** 行を、折らない語とそれ以外に分ける（at はその語の行の中の位置） */
function split(line: string): { text: string; nb: boolean; at: number }[] {
  const out: { text: string; nb: boolean; at: number }[] = []
  let at = 0
  for (const m of line.matchAll(NOWRAP)) {
    if (m.index > at) out.push({ text: line.slice(at, m.index), nb: false, at })
    out.push({ text: m[0], nb: true, at: m.index })
    at = m.index + m[0].length
  }
  if (at < line.length || !out.length) out.push({ text: line.slice(at), nb: false, at })
  return out
}

function marks(text: string, atHead: boolean): Piece[] {
  const out: Piece[] = []
  let rest = text
  const head = atHead ? HEAD.exec(rest) : null
  if (head) {
    out.push({ text: head[0], k: true })
    rest = rest.slice(head[0].length)
  }
  // 分け目の正規表現に組（）があるので、split は記号も残す。奇数番目が記号
  rest.split(INLINE).forEach((part, i) => {
    if (part) out.push(i % 2 ? { text: part, k: true } : { text: part })
  })
  return out
}

/** 元の文字の 1 行。mark が true なら、Jade が見た目に変える記号に色を付ける */
export function units(line: string, mark: boolean): Unit[] {
  return split(line).map(({ text, nb, at }) => ({ nb, pieces: mark ? marks(text, at === 0) : [{ text }] }))
}

/** 変数付きコピーで、値を埋めて貼り付けた行（{{名前}}・{{名前=既定値}} を値に替える。替えた所は k） */
export function fill(line: string, values: Record<string, string>): Unit[] {
  const filled = line.replace(VARIABLE, (_, name: string) => {
    const v = values[name]
    if (v === undefined) throw new Error(`変数の値が無い: ${name}`)
    return `\u0000${v}\u0000`
  })
  // 値の前後に印（\u0000）を置いてから分け、印の間を k にする
  return split(filled).map(({ text, nb }) => ({
    nb,
    pieces: text
      .split("\u0000")
      .map((part, i) => ({ text: part, k: i % 2 === 1 }))
      .filter((p) => p.text),
  }))
}
