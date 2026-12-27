// 編集欄の無作為の操作（Electron 版の test/renderer/randomops.js の書き起こし。docs/parity-random.md）。
//   本物の編集欄（ウィンドウを出さない release 版）に、入力・キー・カーソルの移動・選択・記号の表示の切り替えを
//   種から決まる並びで送り、1 操作ごとに「どんな操作でも成り立つ約束（不変条件）」を確かめる:
//     ・アプリが落ちない（errors.log に panic が無い）。フォーカスが本文から外れない
//     ・選択が本文の中にある
//     ・文字の入力は、選択を打った文字に置き換えた本文になる（単純な手本と比べる。選んだ文字の上の ` * _ ~ $ [ は囲む。
//       括弧の自動の閉じが働く形は比べない）
//     ・Markdown の記号を常に見せる・隠すを切り替えても、本文と選択が変わらない
//   並びの最後に、Ctrl+Z を本文が変わらなくなるまで押すと、最初の本文に戻る。
//   失敗したら、並びを縮めて（rng.mjs の shrink）、種・何回目か・縮めた並びを出す。
//   ケース（cases/random-editor.test.mjs）と、長く回す命令（tools/e2e/random/run.mjs）が使う。
import { rng, shrink } from './rng.mjs';
import { hoverLink } from './hover.mjs';

// 最初の本文（Electron 版の DOCS と同じ。境目でこわれやすい形）
export const DOCS = [
  '',
  '# 見出し\n\n本文 **太字** と `code` と [[メモ]] と #タグ\n',
  '- 項目\n  - 入れ子\n- [ ] 未完了\n- [x] 完了\n\n1. 番号\n2. 次\n',
  '| 列A | 列B |\n|---|---|\n| 1 | **太** |\n| `c` | [[メモ]] |\n',
  '```js\nconst a = 1;\n```\n\n$$\nx^2\n$$\n',
  '> 引用\n> 2 行目\n\n> [!NOTE] 補足\n> 本文\n\npassword: hunter2\n',
  '> [!NOTE]- 閉じる\n> 本文\n> 2 行目\n\n> [!TIP]+ 開く\n> 本文\n\n後ろ\n',
  '見出し\n---\n\n本文 $x$ と ~~消し~~ と *斜体*\n\n---\n',
  // 画面に収まらない長い本文（jade-rs で足した。R140）。短い本文だけでは、スクロールが動かず、元に戻す・やり直すで
  //   一番上へ飛ぶ不具合を見られなかった。カーソル・選択の位置は本文の長さの割合で決めるので、多くは下の方になる
  `${Array.from({ length: 150 }, (_, i) => (i % 25 === 0 ? `## 節 ${i}` : `行 ${i} の本文`)).join('\n')}\n\n- 項目\n- [ ] 未完了\n\n| 列A | 列B |\n|---|---|\n| 1 | 2 |\n`,
];

// 自分のメモ（E2E のメモ「乱」）を指すリンクのある本文（jade-rs で足した）。リンクのプレビューの中身を求めるとき、
//   リンク先の編集欄を読む。リンク先が自分のメモだと、update の中の自分を読んで落ちた（2.6.0。cases/linkpreview）。
//   DOCS には入れない（並びの種が同じなら同じ本文を選ぶように。乗せる手と同じく、別の種で選ぶ。makeRun）
export const SELF_DOC = '# 見出し\n\n目次: [[乱]] と [[乱#見出し]]\n\n## 節\n本文 [[メモ]] と **太字**\n';
// 乗せる手（マウスをリンクに乗せる・Ctrl を押して乗せる）を、1 操作の後に挟む割合と、自分のリンクの本文にする割合
const HOVER_RATE = 0.2;
const SELF_DOC_RATE = 0.25;
// 乗せる手と自分のリンクの本文は、並びの種とは別の種で決める（足しても、前からある操作の種類と順は変わらない）。
//   ただし、4 回に 1 回ほど最初の本文が SELF_DOC になり、乗せる手が挟まるので、2026-12-02 より前に見つけた種の
//   「何回目」は、そのままでは再現しない（docs/parity-random.md）
const SIDE_SALT = 0x5eed;

// 操作の後に、一番上へ飛んでいないか（R140・R160）: カーソルの行がこの行より下なのに、見えている一番上の行が
//   0 行目になったら破れ（カーソルが上の方なら、一番上が見えていて正しい）
const TOP_JUMP_LINES = 40;

// 入力する文字（Electron 版の TEXT から改行を除いたもの。改行は Enter のキーで入れる。
//   jade-rs の text の命令は IME の確定と同じ道で、確定に改行は来ないため）
const UNITS = [...'#*`|-$[]>!~_ あa1().'];

// 押すキー（Electron 版の KEYS を、E2E の書き方にしたもの。Mod は Ctrl）と、jade-rs で足した PageUp・PageDown（R46）
export const KEYS = [
  'Enter', 'Backspace', 'Delete', 'Tab', 'Shift+Tab', 'Ctrl+B', 'Ctrl+I', 'Ctrl+E', 'Ctrl+Shift+X',
  'Alt+ArrowUp', 'Alt+ArrowDown', 'Shift+Alt+ArrowUp', 'Shift+Alt+ArrowDown', 'Shift+Alt+ArrowLeft', 'Shift+Alt+ArrowRight',
  'Ctrl+Enter', 'Ctrl+Shift+8', 'Ctrl+Shift+9', 'Ctrl+Z', 'Ctrl+Y',
  'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown',
];

// 括弧の自動の閉じ（editor/autopair.rs の PAIRS）にかかる文字。1 文字だけ打ったときは手本と比べない
const PAIRED = new Set([...'(){}"「」『』（）【】《》']);
// 選んでいる文字の上で 1 文字だけ打つと、選んだ文字を囲む記号（Electron 版の typing.js 11 行の WRAP）
const WRAP = { '`': '`', '*': '*', _: '_', '~': '~', $: '$', '[': ']' };

// 文字を打ったあとの本文として正しいものの一覧。比べられない形（括弧の自動の閉じ）なら null。
//   囲むのは、選択が 1 行の中で、コードの中でないときだけ（typing.js 20 行）。コードの中かは手本では決めないので、
//   1 行の選択では、囲んだものと置き換えたもののどちらも正しいとする
function typed(text, from, to, s) {
  if (s.length === 1 && PAIRED.has(s)) return null;
  const replaced = text.slice(0, from) + s + text.slice(to);
  if (s.length === 1 && WRAP[s] && from < to && !text.slice(from, to).includes('\n')) {
    return [text.slice(0, from) + s + text.slice(from, to) + WRAP[s] + text.slice(to), replaced];
  }
  return [replaced];
}

// 1 つの並び（最初の本文と操作）を、種から作る。位置は 0〜1 の割合で持ち、そのときの本文の長さに合わせる（Electron 版と同じ）
export function makeRun(seed, maxOps = 25) {
  const r = rng(seed);
  const side = rng(BigInt(seed) ^ BigInt(SIDE_SALT));
  const picked = r.pick(DOCS);
  const doc = side.float() < SELF_DOC_RATE ? SELF_DOC : picked;
  const n = 1 + r.int(maxOps);
  const ops = [];
  for (let i = 0; i < n; i++) {
    // wheel: ホイールで流す（カーソルは動かさない。R140。カーソルを動かすだけでは、遠い行へ流れない R135 のため画面が動かず、
    //   スクロールした所での元に戻すを通らなかった）
    // margin: 見えている行の右の端か左の余白で押して、別の行まで運ぶ（R167。表の行のセルの外で押しても選び始めなかった）
    const kind = r.weighted([[4, 'type'], [5, 'key'], [2, 'cursor'], [2, 'select'], [1, 'marks'], [2, 'wheel'], [1, 'margin']]);
    if (kind === 'type') ops.push({ op: 'type', text: Array.from({ length: 1 + r.int(4) }, () => r.pick(UNITS)).join('') });
    else if (kind === 'key') ops.push({ op: 'key', key: r.pick(KEYS) });
    else if (kind === 'cursor') ops.push({ op: 'cursor', at: r.float() });
    else if (kind === 'select') ops.push({ op: 'select', from: r.float(), to: r.float() });
    else if (kind === 'wheel') ops.push({ op: 'wheel', notches: 2 + r.int(12) });
    else if (kind === 'margin') ops.push({ op: 'margin', line: r.float(), right: r.float() < 0.5, to: r.float() });
    else ops.push({ op: 'marks', on: r.float() < 0.5 });
    // 乗せる手（リンクの選び方 at・Ctrl を押すか）。別の種で決める
    if (side.float() < HOVER_RATE) ops.push({ op: 'hover', at: side.float(), ctrl: side.float() < 0.5 });
  }
  return { doc, ops };
}

export const describeOp = (o) =>
  o.op === 'type' ? `入力 ${JSON.stringify(o.text)}`
  : o.op === 'key' ? `キー ${o.key}`
  : o.op === 'cursor' ? `カーソル ${o.at.toFixed(2)}`
  : o.op === 'select' ? `選択 ${o.from.toFixed(2)}〜${o.to.toFixed(2)}`
  : o.op === 'wheel' ? `ホイールで下へ ${o.notches} 目盛り`
  : o.op === 'hover' ? `リンクに${o.ctrl ? ' Ctrl を押して' : ''}乗せる ${o.at.toFixed(2)}`
  : o.op === 'margin' ? `${o.right ? '右の端' : '左の余白'}で押して運ぶ ${o.line.toFixed(2)}→${o.to.toFixed(2)}`
  : `記号を常に見せる ${o.on ? 'オン' : 'オフ'}`;

class Broken extends Error {}

// カーソルが、カーソルの行の、欄の中で見えている所にあるか（R138）。描いた後の確かめ（次のコマ）を待つ。
//   カーソルの位置を読めない（描いた形の表のセルの中・画像の行など、字の位置が無い）ときは見ない
async function checkCaretShown(app, cur, where) {
  for (let i = 0; i < 2; i++) await app.send('frame');
  const s = await app.state();
  const line = s.doc.text.slice(0, s.doc.selection[1]).split('\n').length - 1;
  const pt = await app.point(s.doc.selection[1]);
  if (!pt) return;
  const el = (await app.elements('ln-')).find((e) => e.id === `ln-${line}`);
  const shown = el?.visible && pt.y >= el.visible[1] - 1 && pt.y + pt.h <= el.visible[1] + el.visible[3] + 1;
  if (!shown) {
    throw new Broken(`${where}: カーソルが欄の中に見えていない（${line} 行目。行の枠 ${JSON.stringify(el?.bounds ?? null)}・見えている所 ${JSON.stringify(el?.visible ?? null)}・カーソル ${JSON.stringify(pt)}。本文の長さ ${cur.text.length}）`);
  }
}

// 本文と選択（UTF-16）を読む。本文が開いていない・フォーカスが外れたら、その時点で失敗にする
async function look(app, where) {
  const why = app.crashed();
  if (why) throw new Broken(`${where}: ${why}`);
  const s = await app.state();
  if (!s.doc) throw new Broken(`${where}: 本文が開いていない`);
  if (s.focus !== 'editor') throw new Broken(`${where}: フォーカスが本文から外れた（focus ${s.focus}・modal ${s.modal ?? 'なし'}）`);
  const [anchor, head] = s.doc.selection;
  const len = s.doc.text.length;
  if (Math.min(anchor, head) < 0 || Math.max(anchor, head) > len) throw new Broken(`${where}: 選択（${anchor}〜${head}）が本文（長さ ${len}）の外にある`);
  return { text: s.doc.text, anchor, head };
}

// 見えている行（#ln-番号）の右の端か左の余白で押し、別の見えている行の真ん中まで運んで離す。押した行の番号と、
//   描いた形の表の行を押したなら、選択の始めになるはずの位置（want）を返す（見えている行が無ければ何もせず null）。
//   表の行は、セルの外の余白を押すことになる（セルの上はセルの編集に入る）
async function marginDrag(app, o, text) {
  const lines = text.split('\n').length;
  const visible = async (n) => {
    const b = (await app.bounds(`#ln-${n}`))?.visible;
    return b && b[3] > 4 ? b : null;
  };
  let n = Math.min(lines - 1, Math.floor(o.line * lines));
  let box = null;
  for (let d = 0; d < lines && !box; d++) {
    for (const c of [n + d, n - d]) {
      if (c >= 0 && c < lines && !box && (box = await visible(c))) n = c;
    }
  }
  if (!box) return null;
  const drawn = (await app.state()).editing.lines;
  if (!drawn.length) return null;
  const t = drawn[Math.min(drawn.length - 1, Math.floor(o.to * drawn.length))].rect;
  // 箇条書きの行の左は、印（チェックの箱）の押せる所なので押さない（チェックが切り替わる。Electron 版も同じ）。右の端で押す
  const list = /^\s*([-*+]|\d+[.)])\s/.test(text.split('\n')[n] ?? '');
  // コードブロックの行（囲いの行を含む）の右の端は「コピー」の札の押せる所（Electron 版も同じ）なので押さない
  //   囲いは ~~~ でも始まる（取り消し線を付けた行が「~~~~…」になり、コピーのボタンを押した。2026-12-26、種 1450）
  const isFence = (l) => /^\s*(```|~~~)/.test(l ?? '');
  const fences = text.split('\n').slice(0, n + 1).filter(isFence).length;
  if (fences % 2 === 1 || isFence(text.split('\n')[n])) return null;
  const right = o.right || list;
  const from = [right ? box[0] + box[2] - 20 : box[0] + 2, box[1] + Math.min(box[3], 28) / 2];
  const want = await tablePress(app, text, n, right, from[1]);
  const to = [t[0] + Math.min(t[2], 40) / 2, t[1] + t[3] / 2];
  await app.mouse('down', ...from);
  await app.mouse('move', (from[0] + to[0]) / 2, (from[1] + to[1]) / 2);
  await app.mouse('move', ...to);
  await app.mouse('up', ...to);
  await app.send('frame');
  return { n, want };
}

// 描いた形の表の行を余白で押したときの、選択の始め（Electron 版の posAtCoords。tools/cm-parity/table-points.mjs で測った）。
//   左の余白は表の前の行の尻（表の頭 - 1）。右の空きは、表の上半分なら表の頭、下半分なら表の尻。
//   表の行でない・表を描いていない（記号を出している）なら undefined、上半分か下半分かを決められなければ null
async function tablePress(app, text, n, right, y) {
  const cells = Object.keys((await app.state()).editing.cells ?? {});
  if (!cells.some((k) => k.startsWith(`${n}:`))) return undefined;
  const lines = text.split('\n');
  let first = n;
  let last = n;
  while (first > 0 && lines[first - 1].trimStart().startsWith('|')) first--;
  while (last + 1 < lines.length && lines[last + 1].trimStart().startsWith('|')) last++;
  const from = lines.slice(0, first).reduce((a, l) => a + l.length + 1, 0);
  const to = lines.slice(0, last + 1).reduce((a, l) => a + l.length + 1, 0) - 1;
  if (!right) return Math.max(0, from - 1);
  const top = (await app.bounds(`#ln-${first}`))?.visible;
  const bottom = (await app.bounds(`#ln-${last}`))?.visible;
  if (!top || !bottom) return null;
  return y >= (top[1] + bottom[1] + bottom[3]) / 2 ? to : from;
}

// 選んでいれば Ctrl+C を押し、クリップボードの中身が、本文のその範囲の原文と同じかを見る（足したカーソルがあれば見ない）
async function checkCopy(app, cur, where) {
  if (cur.anchor === cur.head) return;
  const s = await app.state();
  if (s.editing.selections.length !== 1) return;
  await app.setClipboard('');
  await app.key('Ctrl+C');
  const clip = await app.clipboard();
  const want = cur.text.slice(Math.min(cur.anchor, cur.head), Math.max(cur.anchor, cur.head));
  if (clip !== want) throw new Broken(`${where}: Ctrl+C の中身が、選んだ範囲の原文と違う\n  原文: ${JSON.stringify(want)}\n  中身: ${JSON.stringify(clip)}`);
}

// 本文が変わらなくなるまで Ctrl+Z を押す（変わらない押下が still 回続いたら終わり。上限あり）
async function undoAll(app, { still = 5, limit = 400 } = {}) {
  let same = 0;
  let before = (await app.state()).doc?.text;
  for (let i = 0; i < limit && same < still; i++) {
    await app.key('Ctrl+Z');
    const now = (await app.state()).doc?.text;
    same = now === before ? same + 1 : 0;
    before = now;
  }
}

// 並びを 1 回当てる。約束が破れたらその説明を返し、破れなければ null
export async function play(app, { doc, ops }) {
  // 今の操作（命令の返事の前にアプリが落ちたときも、どの操作の後かを破れの文に入れるため。既知の見分けがこれを見る）
  let where = '最初の本文を入れるとき';
  try {
    await app.setPrefs({ alwaysShowMarks: false });
    await app.loadDoc(doc);
    let cur = await look(app, '最初の本文を入れたあと');
    if (cur.text !== doc) throw new Broken(`最初の本文が入らない: ${JSON.stringify(cur.text)}`);
    for (let i = 0; i < ops.length; i++) {
      const o = ops[i];
      where = `${i + 1} 番目の操作（${describeOp(o)}）のあと`;
      const at = (ratio) => Math.round(ratio * cur.text.length);
      // 操作の前のスクロール（どの操作でも、一番上へ飛んでいないかを見る。R140・R160。もともと一番上なら、飛んだとは
      //   言わない。遠い行へ流れない R135 と分ける）
      const scrollBefore = (await app.state()).editing.scroll;
      let pressed = null;
      if (o.op === 'type') await app.type(o.text);
      else if (o.op === 'key') {
        await app.key(o.key);
        // 1 行目で戻す字下げの無い Shift+Tab は、題へ移る（title-shift-tab.test.mjs）。本文の操作を続けるので、同じ選択で本文へ戻す
        if (o.key === 'Shift+Tab') {
          const s = await app.state();
          if (s.focus === 'other' && !s.modal && s.doc) await app.select(...s.doc.selection);
        }
      } else if (o.op === 'cursor') await app.select(at(o.at));
      else if (o.op === 'select') await app.select(at(o.from), at(o.to));
      else if (o.op === 'margin') pressed = await marginDrag(app, o, cur.text);
      else if (o.op === 'hover') await hoverLink(app, cur.text, o);
      else if (o.op === 'wheel') {
        const [w, h] = (await app.state()).viewport;
        await app.wheelAt(w * 0.65, h * 0.5, o.notches);
        await app.send('frame');
      }
      else await app.setPrefs({ alwaysShowMarks: o.on });
      const next = await look(app, where);
      const want = o.op === 'type' ? typed(cur.text, Math.min(cur.anchor, cur.head), Math.max(cur.anchor, cur.head), o.text) : null;
      if (want !== null) {
        if (!want.includes(next.text)) throw new Broken(`${where}: 本文が手本と違う\n  手本: ${want.map((w) => JSON.stringify(w)).join(' か ')}\n  本文: ${JSON.stringify(next.text)}`);
      }
      if (scrollBefore[0] > 0) {
        const s = await app.state();
        const caretLine = next.text.slice(0, next.head).split('\n').length - 1;
        if (s.editing.scroll[0] === 0 && caretLine > TOP_JUMP_LINES) {
          throw new Broken(`${where}: スクロールが一番上へ飛んだ（前は ${scrollBefore[0]} 行目から見えていた。カーソルは ${caretLine} 行目）`);
        }
      }
      // 打った後・本文か選択を変えたキーの後は、カーソルが欄の中に見えている（CodeMirror は、これらの後に scrollIntoView する。
      //   R138。一番下の行の折り返し・高さの違う行の後の最後の行で、カーソルが欄の下に隠れた）。ホイール・カーソルを置く命令
      //   （E2E の select）の後は、カーソルが画面の外にあってよい
      const changed = next.text !== cur.text || next.anchor !== cur.anchor || next.head !== cur.head;
      if (o.op === 'type' || (o.op === 'key' && changed)) await checkCaretShown(app, next, where);
      // 余白で押して運んだら、選択の始めは押した行にある（R167）。描いた形の表の行なら、Electron 版と同じ所
      //   （左の余白は表の前の行の尻、右の空きは表の上半分なら表の頭・下半分なら表の尻。R167 のレビュー）
      if (pressed !== null) {
        const anchorLine = next.text.slice(0, next.anchor).split('\n').length - 1;
        if (pressed.want === undefined && anchorLine !== pressed.n) {
          throw new Broken(`${where}: ${pressed.n} 行目を押して運んだのに、選択の始めが ${anchorLine} 行目にある（押した所から選び始めていない）`);
        }
        if (pressed.want != null && next.anchor !== pressed.want) {
          throw new Broken(`${where}: 表の ${pressed.n} 行目の余白を押して運んだのに、選択の始めが ${next.anchor}（Electron 版は ${pressed.want}。表の頭・尻か、その前の行の尻）`);
        }
      }
      // 選んでいれば、Ctrl+C の中身は、本文のその範囲の原文と同じ（表・画像などの描いた形をまたいでも。R167）
      await checkCopy(app, next, where);
      if (o.op === 'marks' && (next.text !== cur.text || next.anchor !== cur.anchor || next.head !== cur.head)) {
        throw new Broken(`${where}: 記号の表示を切り替えただけで、本文か選択が変わった\n  前: ${JSON.stringify(cur)}\n  後: ${JSON.stringify(next)}`);
      }
      cur = next;
    }
    where = '最後まで元に戻すとき';
    await undoAll(app);
    const back = await look(app, '最後まで元に戻したあと');
    if (back.text !== doc) throw new Broken(`最後まで元に戻しても、最初の本文に戻らない\n  最初: ${JSON.stringify(doc)}\n  戻した結果: ${JSON.stringify(back.text)}`);
    return null;
  } catch (e) {
    if (e instanceof Broken) return e.message;
    // 命令の返事が無い・アプリが終わったなども、約束が破れたとして返す（どの操作の後か、落ちたのならその説明を先に）
    const why = app.crashed();
    return `${where}: ${why ? `${why}\n` : ''}${e.message}`;
  }
}

// 既知の不具合（直す担当は親が決める。docs/parity-random.md）。破れの文がこれに当たれば、数えて続ける
export const KNOWN = [
  // 種 5344（R105）: 最後の行を含む後ろ向きの選択で Alt+↓ を押すと、選択が本文の外を指し、doc_stats が範囲の外を切り出して落ちる。
  //   editor/mod.rs のほかの切り出しの panic まで既知にしないよう、行を移すキー（Alt+↑↓）の直後に落ちたものだけにする
  {
    id: '最後の行を含む選択で Alt+↑↓ を押すと落ちる（editor/mod.rs の doc_stats。R105）',
    test: (m) => /（キー (?:Shift\+)?Alt\+Arrow(?:Up|Down)）のあと/.test(m) && /editor\\mod\.rs:\d+:\d+:\s*end byte index \d+ is out of bounds/.test(m),
  },
  // 種 91: 後ろ向きの複数行の選択で、箇条書き・番号付き（Ctrl+Shift+8・9）にすると、選択が字の途中を指し、
  //   補完の処理（editor/assist.rs の update_completion）か、本文の位置の読み替え（editor/buffer.rs。種 1500052）が、
  //   字の途中で切り出して落ちる。前向きの選択なら落ちない
  {
    id: '後ろ向きの選択で箇条書き・番号付きにすると落ちる（editor/assist.rs・buffer.rs）',
    test: (m) => /（キー Ctrl\+Shift\+[89]）のあと/.test(m) && /editor\\(?:assist|buffer)\.rs:\d+:\d+:\s*end byte index \d+ is not a char boundary/.test(m),
  },
];
export const knownOf = (message) => KNOWN.find((k) => k.test(message))?.id ?? null;

// 破れの種類（縮めるときに、最初の破れと同じ種類かを見る）。落ちたなら panic の場所（ファイル）、
// 約束の破れなら、「N 番目の操作（…）のあと: 」を除いた最初の行の、数を # にしたもの
export function kindOf(message) {
  const panic = message.match(/panicked at ([^\s:]+(?::\d+)?)/);
  if (panic) return `panic ${panic[1].replace(/:\d+$/, '')}`;
  const first = message.replace(/^\d+ 番目の操作（[^）]*）のあと: /, '').split('\n')[0];
  return first.replace(/\d+(\.\d+)?/g, '#');
}

// 種 seed から runs 通りの並びを回す。{ failure, app } を返す。failure は、破れたら並びを縮めた { seed, run, doc, ops, message }、
//   破れなければ null。app は最後に使ったアプリ（既知の落ち方で起動し直したら、新しい方。片付けは呼んだ側）。
//   通りごとの種は seed + 何通り目か（失敗した 1 通りだけを、その種でやり直せる）。
//   fresh（無くてもよい）は、メモを開いた新しいアプリを返す関数。アプリが落ちたときは、試す並びごとにこれで起動し直して縮める。
//   既知の不具合（KNOWN）に当たったら onKnown(id, 種) を呼び、落ちていれば fresh で起動し直して続ける
//   （fresh が無ければ、そこで止めて null を返す）
//   until（無くてもよい）が偽になったら、そこで止め、{ failure: null, app, stopped: 回し終えた数 } を返す（関門のケースが、
//   時間切れの前に、種と進み具合を出して落ちるため）
export async function explore(app, { seed, runs, maxOps = 25, onProgress = () => {}, shrinkTries = 60, fresh = null, onKnown = () => {}, until = () => true }) {
  for (let i = 0; i < runs; i++) {
    if (!until()) return { failure: null, app, stopped: i };
    const runSeed = seed + i;
    const run = makeRun(runSeed, maxOps);
    const message = await play(app, run);
    onProgress(i + 1);
    if (!message) continue;
    const known = knownOf(message);
    if (known) {
      onKnown(known, runSeed);
      if (!app.crashed()) continue;
      if (!fresh) return { failure: null, app };
      await app.kill().catch(() => {});
      app = await fresh();
      continue;
    }
    let ops = run.ops;
    let last = message;
    // 縮める（shrinkTries が 0 なら縮めない）。落ちていなければ同じアプリで、落ちたなら起動し直して試す
    // （起動し直せなければ縮めずに出す）。候補は、最初の破れと同じ種類（kindOf）で、既知でないものだけを「当たる」とする
    // （別の破れにすり替わって、最初の破れと関わらない並びに縮むのを防ぐ）
    const crashed = !!app.crashed();
    const kind = kindOf(message);
    if (shrinkTries > 0 && (!crashed || fresh)) {
      ops = await shrink(run.ops, async (cand) => {
        const target = crashed ? await fresh() : app;
        try {
          const m = await play(target, { doc: run.doc, ops: cand });
          const hit = !!m && !knownOf(m) && kindOf(m) === kind;
          if (hit) last = m;
          return hit;
        } finally {
          if (crashed) await target.kill().catch(() => {});
        }
      }, { tries: shrinkTries });
    }
    return { failure: { seed: runSeed, run: i + 1, doc: run.doc, ops, original: run.ops.length, message: last }, app };
  }
  return { failure: null, app };
}

// 失敗の知らせを、例のテストに写せる形の文にする
export function report(f) {
  return [
    `約束が破れました: ${f.message}`,
    `種 ${f.seed}（${f.run} 通り目。JADE_RANDOM_SEED=${f.seed} JADE_RANDOM_RUNS=1 でこの並びだけをやり直せる）`,
    `最初の本文: ${JSON.stringify(f.doc)}`,
    f.ops.length === f.original ? `並び（${f.original} 個。縮めていない）:` : `縮めた並び（${f.original} 個から ${f.ops.length} 個）:`,
    ...f.ops.map((o, i) => `  ${i + 1}. ${describeOp(o)}`),
    `並びの JSON: ${JSON.stringify(f.ops)}`,
  ].join('\n');
}
