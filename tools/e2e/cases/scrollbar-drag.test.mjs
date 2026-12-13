// （jade-rs）スクロールバーのつまみをつかんで少しずつ動かしたとき、つまみがマウスに付いてきて、つまみと中身が跳ばない
//   （2026-12-07 のユーザーの報告「ドラッグする時に、たまにスクロールバーがジャンプすることがある」。R216）。
//   本文・検索の結果・プレビューの小窓は、見えている行だけを組む一覧で、全体の長さを測ってある行の高さの中央値で見積もる
//   （scrollbar.rs の list_metrics）。高さの違う行が交じると、動かすたびに見えている行が入れ替わって見積もりが変わる
import assert from 'node:assert/strict';
import { describe, it, withApp, X } from '../lib.mjs';
import { barIn, dragAlong, dragDownUp, dragTo, SLACK, stalls } from '../scrollbar.mjs';

// 高さの違う行を、所ごとに偏らせて並べる（見えている行の高さの中央値が、場所によって大きく変わるように）
const PARA = '折り返す長い段落の文です。'.repeat(30);
const FENCE = '```';
function section(n) {
  const short = Array.from({ length: 40 }, (_, i) => `短い行 ${n}-${i}`).join('\n');
  const paras = Array.from({ length: 12 }, (_, i) => `${n}-${i} ${PARA}`).join('\n\n');
  const code = `${FENCE}js\n${Array.from({ length: 10 }, (_, i) => `const v${n}_${i} = ${i};`).join('\n')}\n${FENCE}`;
  const table = `| 列1 | 列2 | 列3 |\n|---|---|---|\n${Array.from({ length: 6 }, (_, i) => `| ${n}-${i} | 値 | ${PARA.slice(0, 40)} |`).join('\n')}`;
  return `## 節 ${n}\n\n${short}\n\n${paras}\n\n${code}\n\n${table}\n`;
}
const DOC = `# 交じる\n\n${Array.from({ length: 8 }, (_, i) => section(i + 1)).join('\n')}最後の行\n`;
const FILES = { '交じる.md': DOC };

const transparent = (c) => !c || c.endsWith('00');

// 窓枠の形: 枠の右の線の上の、太さ 3px の印。溝は本文の行の並びの見えている所
async function frameMark(app) {
  const pane = await app.target('#pane-l');
  const strip = { x: pane.x + pane.w - 12, y: pane.y, w: 12, h: pane.h };
  const vp = (await app.state()).editing.viewport_y;
  return {
    axis: 'y',
    track: vp,
    async thumb() {
      const p = await app.painted(strip);
      const q = p.quads.find((q) => !transparent(q.background) && q.bounds[2] <= 4 && q.bounds[3] >= 10);
      return q ? { x: q.bounds[0], y: q.bounds[1], w: q.bounds[2], h: q.bounds[3] } : null;
    },
  };
}

// 本文の、画面に見えている位置（見えている所の上の端にかかる行の番号と、その行の上の端からの量）。描いた行から読むので、
//   見積もりにも、行の番号と行の中の量の組（行より長い量を持てる）にもよらない
async function pos(app) {
  const e = (await app.state()).editing;
  const top = e.viewport_y[0];
  const l = e.lines.find((l) => l.rect && l.rect[1] + l.rect[3] > top + 0.5);
  return l ? [l.ix, Math.max(0, top - l.rect[1])] : [Infinity, 0];
}

// 最後の行が、見えている所の中に描かれているか（本文の本当の終わりまで届いたか）
async function atEnd(app) {
  const e = (await app.state()).editing;
  const last = e.lines.find((l) => l.ix === e.kinds.length - 1);
  return !!last && last.rect[1] + last.rect[3] <= e.viewport_y[1] + 1;
}

async function openMixed(app) {
  await app.openMemo('交じる');
  await app.waitFor((s) => s.editing?.lines.length > 10, { message: 'メモが開きません' });
  await app.send('frame');
}

// 本文: 跳ばないことに加え、溝の下の端で本当の終わりへ、上の端で頭へ届くこと・離した瞬間につまみが溝の下の端に残ることを見る。
//   はじめて下の端まで動かすと、途中の行を測るので、1 行の高さの見積もり（測ってある行の平均）が変わり、離すとつまみの長さが
//   変わる（このメモで 22.2 → 16.0px。下の端はそのままで、上の端が 6.2px 動く）。長さは見積もりの全体の長さに合わせるので変わってよく、
//   見るのは位置（下の端に残る）だけにする。測り済みのメモで、離してもつまみが動かないことは、下の checkMeasured が見る
async function checkBody(app, bar) {
  const { held, released, bottom } = await dragDownUp(app, bar, { content: () => pos(app), atBottom: () => atEnd(app) });
  assert.ok(bottom, '溝の下の端まで動かしても、本文の終わりに届かない');
  assert.deepEqual((await app.state()).editing.scroll, [0, 0], '溝の上の端まで動かしても、本文の頭に届かない');
  const end = (t) => t.y + t.h;
  assert.ok(Math.abs(end(released) - end(held)) <= 1, `離した瞬間に、つまみの下の端が ${(end(released) - end(held)).toFixed(1)}px 動いた`);
}

describe('（jade-rs）本文のスクロールバーのつまみをつかんで動かす', () => {
  it('（jade-rs）ブロックの形: 高さの違う行が交じるメモで、右端のつまみを少しずつ動かしても、つまみはマウスに付いてきて、本文は逆戻りしない', () =>
    withApp({ files: FILES, prefs: { shape: 'block' } }, async (app) => {
      await openMixed(app);
      await checkBody(app, await barIn(app, await app.target('#pane-l')));
    }));

  it('（jade-rs）窓枠の形: 高さの違う行が交じるメモで、枠の線の上の印を少しずつ動かしても、印はマウスに付いてきて、本文は逆戻りしない', () =>
    withApp({ files: FILES, prefs: { shape: 'frame' } }, async (app) => {
      await openMixed(app);
      await checkBody(app, await frameMark(app));
    }));
});

// 測り済みのメモ（一度、下の端まで動かして戻し、行の高さを測ってある）でも、溝の端から端までで本文が頭から終わりまで動き
//   （端の手前に、つまみが動いても本文が動かない所が無い）、溝の途中で離した瞬間に、つまみも本文も動かない（2026-12-08 のレビューで、
//   離した瞬間に溝の 3/4 で 166px 跳び、溝の 71〜75% で本文が終わりに着いて残りが動かなかった。R216）
// 高い段落（折り返す長い段落）が頭に多く、後ろは 1 行の行ばかりのメモ（見えている行の高さの中央値が、頭と後ろで大きく違う）
const TALL_HEAD = `# 頭\n\n${Array.from({ length: 40 }, (_, i) => `${i} ${PARA}`).join('\n\n')}\n\n${Array.from({ length: 400 }, (_, i) => `短い行 ${i}`).join('\n')}\n最後の行\n`;

// pos に、一覧の上の端（editing.scroll の [行, 行の中]）を足した並び。コードブロックの行は描いた行の枠に出ないので、
//   上の端がコードブロックの中にある間は pos がその下の行の頭のまま変わらない。上の端も見て、動いたかを決める
async function posAndTop(app) {
  const [p, s] = [await pos(app), (await app.state()).editing.scroll];
  return [...p, ...s.map(Number)];
}

// 溝の端の手前で本文が止まった歩を、つまみの位置（溝の何 %）で出す
const stalled = (s) => `つまみが溝の ${s.map((f) => `${(f * 100).toFixed(1)}%`).join('・')} の所で、本文が動かなかった`;

async function checkMeasured(app, bar) {
  // はじめて下の端まで動かす（測っていない行が多い）。端の手前で本文が止まらない
  const first = await dragAlong(app, bar, 1, () => posAndTop(app));
  assert.deepEqual(first.jumps, [], 'はじめて下へ動かしている間に跳んだ');
  assert.ok(await atEnd(app), 'はじめて溝の下の端まで動かしても、本文の終わりに届かない');
  const firstStalls = stalls(first.samples);
  const t = await bar.thumb();
  await app.mouse('up', t.x + t.w / 2, t.y + t.h / 2);
  await app.send('frame');
  // 上の端まで戻す（これで全部の行を測ってある）
  const up = await dragAlong(app, bar, -1, () => posAndTop(app));
  assert.deepEqual(up.jumps, [], '上へ戻している間に跳んだ');
  const t2 = await bar.thumb();
  await app.mouse('up', t2.x + t2.w / 2, t2.y + t2.h / 2);
  await app.send('frame');
  // 溝の 1/2・3/4 で離す。離す前と後で、つまみも本文も動かない
  for (const frac of [0.5, 0.75]) {
    const r = await dragTo(app, bar, frac, () => posAndTop(app));
    assert.ok(Math.abs(r.released.y - r.held.y) <= SLACK, `溝の ${frac} で離した瞬間に、つまみが ${(r.released.y - r.held.y).toFixed(1)}px 動いた`);
    assert.deepEqual(r.releasedPos.map((v) => Math.round(v)), r.heldPos.map((v) => Math.round(v)), `溝の ${frac} で離した瞬間に、本文が動いた`);
  }
  // 頭へ戻して、もう一度下の端まで動かす（測り済み）。端の手前で本文が止まらない
  await dragTo(app, bar, 0);
  const again = await dragAlong(app, bar, 1, () => posAndTop(app));
  assert.deepEqual(again.jumps, [], '測り済みのメモで、下へ動かしている間に跳んだ');
  assert.deepEqual(stalls(again.samples), [], `測り済みのメモで、${stalled(stalls(again.samples))}`);
  const t3 = await bar.thumb();
  await app.mouse('up', t3.x + t3.w / 2, t3.y + t3.h / 2);
  // はじめて動かすときは、下の端の 1 画面ぶんの行をまだ測っていないので、いちばん下までスクロールした所を平均の高さで見積もる。
  //   本当の行が平均より低いと、本当の終わりが見積もりより手前で、溝の下の端の手前で本文が先に終わりに着く。止まってよいのは、
  //   溝の下の端から 1 画面ぶん（つまみの長さの、溝に対する割合）の中だけ（高い段落が頭に多いメモで、溝の 98.3〜99.6%）
  const screen = t.h / (bar.track[1] - bar.track[0]);
  const early = firstStalls.filter((f) => f < 1 - screen);
  assert.deepEqual(early, [], `はじめて動かしたとき、溝の下の端の 1 画面ぶんより手前で、${stalled(early)}`);
}

describe('（jade-rs）測り済みのメモで、本文のスクロールバーのつまみを動かして離す', () => {
  it('（jade-rs）高さの違う行が交じるメモ: 溝の端の手前で本文が止まらず、溝の 1/2・3/4 で離しても、つまみも本文も動かない', () =>
    withApp({ files: FILES, prefs: { shape: 'block' } }, async (app) => {
      await openMixed(app);
      await checkMeasured(app, await barIn(app, await app.target('#pane-l')));
    }));

  it('（jade-rs）高い段落が頭に多いメモ: 溝の端の手前で本文が止まらず、溝の 1/2・3/4 で離しても、つまみも本文も動かない', () =>
    withApp({ files: { '頭.md': TALL_HEAD }, prefs: { shape: 'block' } }, async (app) => {
      await app.openMemo('頭');
      await app.waitFor((s) => s.editing?.lines.length > 5, { message: 'メモが開きません' });
      await app.send('frame');
      await checkMeasured(app, await barIn(app, await app.target('#pane-l')));
    }));

  it('（jade-rs）窓枠の形: 高さの違う行が交じるメモで、溝の端の手前で本文が止まらず、溝の 1/2・3/4 で離しても、印も本文も動かない', () =>
    withApp({ files: FILES, prefs: { shape: 'frame' } }, async (app) => {
      await openMixed(app);
      await checkMeasured(app, await frameMark(app));
    }));
});

// 高さ 0 の行（図のソースの行・畳んだコールアウトの中の行）も、本文の位置の 1 行に数えていたので、つまみを動かしても本文が止まる
//   区間があり（図 2 つと畳んだ 200 行のメモで、溝の 15〜20%・33〜70%・74〜79%）、ホイールで渡ると、つまみが一度に動いた
//   （図で 42px、畳んだ 200 行で 262px。2026-12-08 のレビュー。R216）。図は描けると 1 行目が画像になり、残りの行は高さ 0
const DIAGRAM = (n) => [`${FENCE}mermaid`, 'graph TD', ...Array.from({ length: 30 }, (_, i) => `  N${n}_${i}[節 ${i}] --> N${n}_${i + 1}[節 ${i + 1}]`), FENCE].join('\n');
const SHORT = (n, k) => Array.from({ length: k }, (_, i) => `短い行 ${n}-${i}`).join('\n');
const PARAS = (n, k) => Array.from({ length: k }, (_, i) => `${n}-${i} ${PARA}`).join('\n\n');
const FOLDED = ['> [!NOTE]- 畳んだログ', ...Array.from({ length: 200 }, (_, i) => `> ログの行 ${i}`)].join('\n');
const HIDDEN_ROWS = ['# 図', SHORT(1, 60), PARAS(1, 6), DIAGRAM(1), SHORT(2, 60), FOLDED, '', PARAS(2, 6), DIAGRAM(2), SHORT(3, 120), '最後の行', ''].join('\n\n');

// 本文が実際にスクロールした量（一覧の上の端より上の、描いた行の高さの合計 ＋ 上の端の行の中の量。高さ 0 の行を渡っても増えない）
const scrolledPx = async (app) => [Math.round((await app.state()).editing.scroll_px)];

// つまみを溝の頭から 3px ずつ下の端まで動かし、本文が止まった区間を返す（溝の下の端から 1 画面ぶんの中は除く。はじめて動かすときは、
//   いちばん下の位置を見積もるので、その中で本文が先に終わりに着いてよい）
async function stallsAlong(app, bar) {
  const r = await dragAlong(app, bar, 1, () => scrolledPx(app));
  const t = await bar.thumb();
  await app.mouse('up', t.x + t.w / 2, t.y + t.h / 2);
  await app.send('frame');
  assert.deepEqual(r.jumps, [], '下へ動かしている間に跳んだ');
  const screen = t.h / (bar.track[1] - bar.track[0]);
  return stalls(r.samples).filter((f) => f < 1 - screen);
}

// ホイールを 1 目盛りずつ回して、頭から終わりまで送る（本文が 3 目盛り続けて動かなければ終わり。図の画像は 1 行で 3,500px
//   ほどあり、渡る間はつまみがほとんど動かないので、つまみでは決めない）。つまみの一歩ごとの動き（px）を返す
async function wheelSteps(app, bar) {
  const pane = await app.target('#pane-l');
  const hover = () => app.hover(pane.x + pane.w - 30, pane.y + pane.h / 2);
  await hover();
  let prev = (await bar.thumb()).y;
  let content = (await scrolledPx(app))[0];
  const steps = [];
  for (let i = 0, still = 0; i < 1000 && still < 3; i++) {
    await app.wheel('#pane-l', 1);
    await hover();
    const t = await bar.thumb();
    steps.push(t.y - prev);
    prev = t.y;
    const now = (await scrolledPx(app))[0];
    still = now === content ? still + 1 : 0;
    content = now;
  }
  return steps;
}

// 一目盛りで、ふだんの一目盛り（ふつうの行の上で動いた歩の中央値）の 4 倍（6px より小さければ 6px）より大きく動いた歩と、逆へ戻った歩。
//   ふだんの一目盛りは、1px 以上動いた歩で決める。描けた図の画像の上の歩（0.01〜0.8px）も入れると、画像の上を渡る歩の数で中央値が
//   0.8〜5.1px と変わり、許す量が 6〜20.6px と回ごとに揺れた（2026-12-13 の関門 ④。図が描ける前にホイールが図を渡った回は通り、
//   描けた後に渡った回は、終わり近くの +7.4〜12.4px の歩で落ちた。その歩は 6e9623d9 でも同じ数で出る。R216 の残る限り）
function oddSteps(steps) {
  const moved = steps.filter((d) => d >= 1).sort((a, b) => a - b);
  const usual = moved[Math.floor(moved.length / 2)] ?? 0;
  const limit = X(Math.max(6, 4 * usual), 0);
  return steps.flatMap((d, i) => (d > limit ? [`${i}: +${d.toFixed(1)}px（ふだん ${usual.toFixed(1)}px）`] : d < -0.5 ? [`${i}: ${d.toFixed(1)}px 戻った`] : []));
}

// 止まった歩（溝の 0〜1）を、続いた区間にまとめて「15.0〜20.2%」の形で出す
function pct(s) {
  const runs = [];
  for (const f of s) {
    const last = runs.at(-1);
    if (last && f - last[1] < 0.012) last[1] = f;
    else runs.push([f, f]);
  }
  return runs.map(([a, b]) => `${(a * 100).toFixed(1)}〜${(b * 100).toFixed(1)}%`).join('・');
}

describe('（jade-rs）図と畳んだ行のあるメモで、本文のスクロールバーを動かす', () => {
  it('（jade-rs）つまみを溝の頭から下の端まで動かすと、はじめても測り済みでも、本文が止まる区間が無い', () =>
    withApp({ files: { '図.md': HIDDEN_ROWS }, prefs: { shape: 'block' } }, async (app) => {
      await app.openMemo('図');
      await app.waitFor((s) => s.editing?.lines.length > 10, { message: 'メモが開きません' });
      await app.send('frame');
      const bar = await barIn(app, await app.target('#pane-l'));
      const first = await stallsAlong(app, bar);
      await dragTo(app, bar, 0);
      const t = await bar.thumb();
      await app.mouse('up', t.x + t.w / 2, t.y + t.h / 2);
      await app.send('frame');
      const again = await stallsAlong(app, await barIn(app, await app.target('#pane-l')));
      assert.deepEqual({ はじめて: pct(first), 測り済み: pct(again) }, { はじめて: '', 測り済み: '' }, 'つまみが溝のこの所にある間、本文が動かなかった');
    }));

  it('（jade-rs）ホイールで頭から終わりまで送ると、はじめても測り済みでも、つまみが一目盛りで大きく動かず、戻らない', () =>
    withApp({ files: { '図.md': HIDDEN_ROWS, '下見.md': ['# 下見', DIAGRAM(1), DIAGRAM(2), ''].join('\n\n') }, prefs: { shape: 'block' } }, async (app) => {
      // 同じ図を先に別のメモで描いておく（描けた図は、同じ中身なら使い回す）。図のメモの行は、開き直すのでまだ測っていない。
      //   描いておかないと、図が描ける前にホイールが図を渡るか、描けた後に渡るかが回ごとに違い、渡る歩の数が 167・226・284 と変わって、
      //   回ごとに別の場面を見ていた（2026-12-13）
      await app.openMemo('下見');
      await app.waitFor((s) => s.webview_results >= 2, { timeout: 20_000, message: '下見の図が描けない' });
      await app.openMemo('図');
      await app.waitFor((s) => s.editing?.lines.length > 10, { message: 'メモが開きません' });
      await app.send('frame');
      const bar = await barIn(app, await app.target('#pane-l'));
      const first = oddSteps(await wheelSteps(app, bar));
      await app.scroll('#pane-l', -1e6);
      await app.send('frame');
      const again = oddSteps(await wheelSteps(app, bar));
      assert.deepEqual({ はじめて: first, 測り済み: again }, { はじめて: [], 測り済み: [] }, 'ホイールの一目盛りで、つまみが大きく動いた・戻った');
    }));

  // 式は描いている間は文字のまま出し、描けると 1 行目が画像になる。描けた時に初めて数えなくすると、はじめて動かす間に式が
  //   次々と描けて全体の行の数が減り、溝の 3/4 で離した瞬間につまみが 161px 跳んだ（式 100 個のメモ。直しの途中で見つけた。R216）
  it('（jade-rs）式の多いメモで、はじめてつまみを動かして溝の 1/2・3/4 で離しても、つまみが跳ばず、本文も動かない', () => {
    const blocks = Array.from({ length: 100 }, (_, i) => [`段落 ${i} の本文です。`, '', '$$', ...Array.from({ length: 6 }, (_, k) => `x_{${k}} = ${i} + ${k}`), '$$', ''].join('\n'));
    return withApp({ files: { '式.md': ['# 式', '', ...blocks, '最後の行', ''].join('\n') }, prefs: { shape: 'block' } }, async (app) => {
      await app.openMemo('式');
      await app.waitFor((s) => s.editing?.lines.length > 10, { message: 'メモが開きません' });
      await app.send('frame');
      const bar = await barIn(app, await app.target('#pane-l'));
      const moved = [];
      for (const frac of [0.5, 0.75]) {
        await dragTo(app, bar, 0);
        const t = await bar.thumb();
        await app.mouse('up', t.x + t.w / 2, t.y + t.h / 2);
        await app.send('frame');
        const r = await dragTo(app, bar, frac, () => scrolledPx(app));
        // はじめては、つまみの長さが測るにつれて変わるので、その分の数 px は許す（図のメモで 3.1px）
        if (Math.abs(r.released.y - r.held.y) > X(8, -1)) moved.push(`溝の ${frac} でつまみが ${(r.released.y - r.held.y).toFixed(1)}px`);
        if (r.releasedPos[0] !== r.heldPos[0]) moved.push(`溝の ${frac} で本文が ${r.releasedPos[0] - r.heldPos[0]}px`);
      }
      assert.deepEqual(moved, [], '離した瞬間に動いた');
    });
  });
});

// 検索の結果（sidebar.rs の result-list-sb）とリンクのプレビューの小窓（editor/assist.rs の lp-body-sb）も、本文と同じ見積もりの一覧
describe('（jade-rs）見積もりの一覧のスクロールバー（検索の結果・プレビューの小窓）のつまみをつかんで動かす', () => {
  it('（jade-rs）検索の結果: 一致した行の数が違う結果が並ぶ一覧で、つまみを少しずつ動かしても、つまみはマウスに付いてくる', () => {
    // 一致した行を出すぶん、結果の行の高さがメモごとに違う
    const files = {};
    for (let i = 0; i < 300; i++) {
      const n = 1 + (i % 7) * (i % 3);
      files[`メモ${String(i).padStart(3, '0')}.md`] = `# メモ${i}\n\n${Array.from({ length: n }, (_, k) => `共通の語 ${k}`).join('\n')}\n`;
    }
    return withApp({ files }, async (app) => {
      await app.click('#search-field');
      await app.type('共通の語');
      await app.waitFor((s) => s.rows?.length > 50, { timeout: 10_000, message: '検索の結果が出ない' });
      await app.send('frame');
      await dragDownUp(app, await barIn(app, await app.target('#list-box')));
    });
  });

  it('（jade-rs）プレビューの小窓: 高さの違う行が交じるメモのプレビューで、つまみを少しずつ動かしても、つまみはマウスに付いてくる', () => {
    const SRC = '# 元\n\n[[交じる]] へのリンク\n';
    return withApp({ files: { ...FILES, '元.md': SRC } }, async (app) => {
      await app.quickOpen('元');
      await app.select(0, 0);
      const c = await app.charCenter(SRC.indexOf('[[交じる]]') + 3);
      await app.hover(c.x, c.y);
      const s = await app.waitFor((s) => s.linkpreview?.preview?.shown && s.linkpreview.preview.card, { message: '小窓が出ない' });
      const [x, y, w, h] = s.linkpreview.preview.card;
      await dragDownUp(app, await barIn(app, { x, y, w, h }));
    });
  });
});
