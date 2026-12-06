// 突き合わせの語彙: 最初の本文の候補と、操作の一覧（docs/cm-parity.md）。
//   キーの名前は jade-rs の E2E の書き方（'Ctrl+Shift+ArrowLeft'）。Electron 版の側は cm.mjs の cdpKey が同じ名前を読む。
//   CodeMirror に入っている割り当ては、cm-bindings.json（run.mjs --dump-bindings で編集欄から読み出したもの）にあり、
//   その全部が KEYS か SKIPPED_KEYS に載っていることを、道具のテスト（tools/cm-parity.test.mjs）が確かめる。

// ---------- 最初の本文の候補 ----------
const LONG = 'これは折り返しを確かめるための長い行です。'.repeat(6) + 'The quick brown fox jumps over the lazy dog. '.repeat(3);
const MANY = Array.from({ length: 120 }, (_, i) => (i % 30 === 0 ? `## 節 ${i}` : `行 ${i} の本文`)).join('\n') + '\n';
export const DOCS = {
  para: '一つ目の段落です。\n\n二つ目の段落 with English words here.\n',
  long: `${LONG}\n\n次の段落\n`,
  ja: '日本語の文章を、語の境目で区切って動けるかを確かめます。東京都は日本の首都です。\n',
  heading: '# 見出し1\n\n本文\n\n## 見出し2\n\n本文 2\n',
  list: '- 項目\n  - 入れ子\n    - 深い\n- 次\n\n1. 番号\n2. 次の番号\n\n- [ ] 未完了\n- [x] 完了\n',
  quote: '> 引用の 1 行目\n> 引用の 2 行目\n\n> [!NOTE] 補足\n> 本文\n',
  code: '前の行\n\n```js\nconst a = 1;\n  return a;\n```\n\n文中の `code` です\n',
  table: '| 列A | 列B |\n|---|---|\n| 1 | **太** |\n| `c` | [[メモ]] |\n\n後ろ\n',
  link: '[リンク](https://example.com) と [[メモ]] と https://example.org/path です\n',
  inline: '本文 **太字** と *斜体* と ~~消し~~ と `コード` の行\n',
  image: '前\n\n![絵](images/a.png)\n\n後ろ\n',
  hr: '上\n\n---\n\n下\n',
  blank: '一\n\n\n\n\n二\n\n\n',
  edges: 'a',
  nonl: '最後に改行が無い\n二行目',
  crlf: '一行目\r\n二行目\r\n',
  emoji: '絵文字 👍🏽 と 👨‍👩‍👧 と が（結合）の行\n',
  empty: '',
  many: MANY,
};

// 関門で回す短い表の本文（段落・箇条書き・行内の書式・コード・長い本文。毎日の操作の多くが当たる 5 つ。tools/gate.ps1。
//   コードは 2026-12-02 のレビューで足した: コードの中の Enter の差が、関門で見えていなかった）
export const QUICK_DOCS = ['para', 'list', 'inline', 'code', 'many'];

// ---------- 操作 ----------
//   { op: 'key', key }・{ op: 'type', text }・{ op: 'paste', text }・{ op: 'select', from, to }（位置は 0〜1 の割合）・
//   { op: 'click', at, clicks, mods }（at の字の左の端を押す。clicks 2 で語、3 で行）・{ op: 'drag', from, to }

// CodeMirror と Jade の割り当て（cm-bindings.json）と、割り当ての無いふつうのキー
export const KEYS = [
  // 文字を消す・改行・字下げ
  'Enter', 'Shift+Enter', 'Ctrl+Enter', 'Backspace', 'Shift+Backspace', 'Ctrl+Backspace', 'Delete', 'Ctrl+Delete', 'Tab', 'Shift+Tab', 'Ctrl+[', 'Ctrl+]',
  // カーソルの移動と選択
  'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown',
  'Shift+ArrowLeft', 'Shift+ArrowRight', 'Shift+ArrowUp', 'Shift+ArrowDown',
  'Ctrl+ArrowLeft', 'Ctrl+ArrowRight', 'Ctrl+ArrowUp', 'Ctrl+ArrowDown',
  'Ctrl+Shift+ArrowLeft', 'Ctrl+Shift+ArrowRight', 'Ctrl+Shift+ArrowUp', 'Ctrl+Shift+ArrowDown',
  'Home', 'End', 'Shift+Home', 'Shift+End', 'Ctrl+Home', 'Ctrl+End', 'Ctrl+Shift+Home', 'Ctrl+Shift+End',
  'PageUp', 'PageDown', 'Shift+PageUp', 'Shift+PageDown',
  'Ctrl+A', 'Alt+L', 'Ctrl+Shift+\\',
  // 行の操作
  'Alt+ArrowUp', 'Alt+ArrowDown', 'Shift+Alt+ArrowUp', 'Shift+Alt+ArrowDown', 'Ctrl+Shift+K', 'Ctrl+Alt+\\',
  // 範囲を広げる・縮める（defaultKeymap の selectParentSyntax は Jade が Ctrl+I に書式を当てたので Shift+Alt+→←）
  'Shift+Alt+ArrowLeft', 'Shift+Alt+ArrowRight',
  // 複数カーソル
  'Ctrl+D', 'Ctrl+Shift+L', 'Ctrl+Alt+ArrowUp', 'Ctrl+Alt+ArrowDown', 'Escape',
  // 元に戻す
  'Ctrl+Z', 'Ctrl+Y', 'Ctrl+Shift+Z', 'Ctrl+U', 'Alt+U',
  // 書式（format.js 285 行〜）
  'Ctrl+B', 'Ctrl+I', 'Ctrl+E', 'Ctrl+Shift+X', 'Ctrl+K', 'Ctrl+Alt+1', 'Ctrl+Alt+2', 'Ctrl+Alt+3', 'Ctrl+Alt+4', 'Ctrl+Alt+0',
  'Ctrl+Shift+8', 'Ctrl+Shift+7', 'Ctrl+Shift+9', 'Shift+Alt+F', 'Ctrl+/', 'Shift+Alt+A',
  // 折りたたみ
  'Ctrl+Shift+[', 'Ctrl+Shift+]', 'Ctrl+Alt+[', 'Ctrl+Alt+]',
];

// 割り当てはあるが、比べない（理由つき）。道具のテストが、割り当ての全部が KEYS かここにあることを見る
export const SKIPPED_KEYS = {
  'Ctrl+Space': '補完の一覧を出すだけで、本文と選択が変わらない（一覧の中身は E2E のケースで見る）',
  'Ctrl+M': 'Tab で焦点を外へ移す切り替え（toggleTabFocusMode）。本文と選択が変わらない',
  // アプリ全体が編集欄より先に受け取る（Electron 版 renderer/navhist.js 72〜83 行が document の捕まえる段で受け、戻る・進むにする。
  //   jade-rs も同じ）。道具は編集欄だけを立てるので、CodeMirror の cursorSyntaxLeft/Right が動いてしまい、測り違いになる
  'Alt+ArrowLeft': 'アプリが先に受け取り、戻る・進むにする（navhist.js 72〜83 行）。道具では測れない',
  'Alt+ArrowRight': 'アプリが先に受け取り、戻る・進むにする（navhist.js 72〜83 行）。道具では測れない',
};

// 打つ字（半角・全角・絵文字・結合文字・記法の記号・括弧の自動の閉じにかかる字）
export const TEXTS = ['a', 'abc def', 'あ', '日本語', '👍', 'が', '*', '`', '[', '(', '「', '**', '#', '- ', '> ', '|'];
// 貼り付ける字（1 行・複数行・URL・表のセル（タブ区切り）・末尾の改行つき）
export const PASTES = ['貼り付け', '一行目\n二行目\n三行目', 'https://example.com/x', 'A\tB\n1\t2', '行\n'];

// ---------- 場面の表 ----------
// 本文ごとに、カーソルを置く所（割合ではなく、行と桁の決まった場所）。どの本文でも同じ決め方で選ぶ
export function anchorsOf(text) {
  const lines = text.split('\n');
  const starts = [];
  let p = 0;
  for (const l of lines) {
    starts.push(p);
    p += l.length + 1;
  }
  const out = new Set([0, text.length]);
  // 2 行目の頭と尻、いちばん長い行の真ん中、最後の空でない行の尻
  if (lines.length > 1) {
    out.add(starts[1]);
    out.add(starts[1] + lines[1].replace(/\r$/, '').length);
  }
  let longest = 0;
  lines.forEach((l, i) => l.length > lines[longest].length && (longest = i));
  out.add(starts[longest] + Math.floor(lines[longest].length / 2));
  const lastFull = lines.map((l, i) => [l, i]).filter(([l]) => l.trim()).at(-1);
  if (lastFull) out.add(starts[lastFull[1]] + lastFull[0].replace(/\r$/, '').length);
  // 書記素（絵文字の ZWJ の連なり・結合文字・サロゲートの組）の途中と、CRLF の間には置かない。矢印やクリックでは届かない場所で、
  //   そこに置いた後の動きは両側で決まりが無い（2026-12-01 に、家族の絵文字の途中に置いた所で 27 件の食い違いが出た）
  const bounds = new Set([text.length]);
  for (const { index } of new Intl.Segmenter('ja', { granularity: 'grapheme' }).segment(text)) bounds.add(index);
  return [...out].filter((pos) => bounds.has(pos) && !(text[pos - 1] === '\r' && text[pos] === '\n')).sort((a, b) => a - b);
}

// 場面の表の全部: 本文 × 置く所 × 操作 1 つ
export function tableCases() {
  const ops = [
    ...KEYS.map((key) => ({ op: 'key', key })),
    ...TEXTS.map((text) => ({ op: 'type', text })),
    ...PASTES.map((text) => ({ op: 'paste', text })),
    { op: 'click', at: 'here', clicks: 2 },
    { op: 'click', at: 'here', clicks: 3 },
  ];
  const cases = [];
  for (const [name, raw] of Object.entries(DOCS)) {
    // 位置は、改行をそろえた本文で数える（CodeMirror も jade-rs も CRLF を LF にして持つ）
    const text = raw.replace(/\r\n?/g, '\n');
    for (const pos of anchorsOf(text)) for (const o of ops) cases.push({ doc: name, start: [pos, pos], ops: [o] });
    // 選択から始める: 1 行目の全部を選んだ所から、打つ・書式・消す・貼る
    const first = text.indexOf('\n') < 0 ? text.length : text.indexOf('\n');
    if (first > 0) for (const o of ops.filter((o) => o.op !== 'click')) cases.push({ doc: name, start: [0, first], ops: [o] });
  }
  return cases;
}

// ---------- 無作為の並び ----------
// r: rng.mjs の乱数
export function randomOp(r) {
  // wait: 人の速さの間（元に戻すのまとまりは、500ms 空くと分かれる。CodeMirror の newGroupDelay。R163）
  const kind = r.weighted([[10, 'key'], [4, 'type'], [1, 'paste'], [2, 'select'], [2, 'click'], [1, 'drag'], [2, 'wait']]);
  if (kind === 'wait') return { op: 'wait', ms: r.pick([100, 300, 700]) };
  if (kind === 'key') return { op: 'key', key: r.pick(KEYS) };
  if (kind === 'type') return { op: 'type', text: r.pick(TEXTS) };
  if (kind === 'paste') return { op: 'paste', text: r.pick(PASTES) };
  if (kind === 'select') return { op: 'select', from: r.float(), to: r.float() };
  if (kind === 'click') return { op: 'click', at: r.float(), clicks: r.pick([1, 1, 1, 2, 3]), mods: r.float() < 0.2 ? 'Shift' : '' };
  return { op: 'drag', from: r.float(), to: r.float() };
}

// avoid: 並べない操作の名前（describeOp の形。run.mjs の --avoid が、場面の表で 1 つだけで食い違った操作を渡す）。
//   1 つで食い違う操作を並べると、並びの多くがそこで止まり、組み合わせでだけ出る食い違いに届かないため
// skipDocs: 使わない本文の候補（run.mjs の --skip-docs。CRLF・画像の行のように、ふつうの操作でも食い違う本文）
export function randomRun(r, maxOps = 12, avoid = new Set(), skipDocs = []) {
  const names = Object.keys(DOCS).filter((d) => !skipDocs.includes(d));
  const doc = r.pick(names);
  const n = 1 + r.int(maxOps);
  const ops = [];
  while (ops.length < n) {
    const o = randomOp(r);
    if (!avoid.has(describeOp(o))) ops.push(o);
  }
  return { doc, start: null, ops };
}

export const describeOp = (o) =>
  o.op === 'key' ? o.key
  : o.op === 'type' ? `打つ ${JSON.stringify(o.text)}`
  : o.op === 'paste' ? `貼る ${JSON.stringify(o.text)}`
  : o.op === 'select' ? `選ぶ ${fmt(o.from)}〜${fmt(o.to)}`
  : o.op === 'click' ? `${o.mods ? `${o.mods}+` : ''}${['', 'クリック', 'ダブルクリック', 'トリプルクリック'][o.clicks]} ${fmt(o.at)}`
  : o.op === 'wait' ? `${o.ms}ms 待つ`
  : `ドラッグ ${fmt(o.from)}→${fmt(o.to)}`;
const fmt = (v) => (typeof v === 'number' ? v.toFixed(2) : v);
