// 検索の表示の「いつも成り立つこと」を、描いた物（要素の枠・字）から確かめる道具（タブの帯の tabstrip.mjs と同じ考え）。
//   2.4.0 でユーザーが「検索の表示がバグっている。量が多いパターン」と指摘した。調べると、本文の中の検索（Ctrl+F）で
//   遠い当たりへ移っても画面が流れず、当たりが見えなかった（docs/regressions.md の R135）。
//   振り方の表のケース（cases/search-volume.test.mjs）と、無作為の操作（random/app.mjs の check）の両方から呼ぶ。
//
//   サイドバーの検索の結果（検索の欄に字があるとき）:
//     ・描いた行（メモのブロック・フォルダの行）が、上から隙間も重なりも無く並ぶ
//     ・描いたメモの行は、状態の rows（一致したメモの並び）の途切れない一続き
//     ・一覧の下に空きがあるなら、最後のメモまで描いている（途中で行が切れて空白にならない）
//     ・字は、どれかの行の中にあり、行の右の端からはみ出さない。字どうしが重ならない
//     ・フォルダの行の件数が、その下に描いた結果のメモの数と同じ（状態の rows で数える）
//   本文の中の検索（Ctrl+F の小窓が開いていて、当たりを選んでいるとき）:
//     ・選んだ当たり（選択の頭）が、本文の欄の中に見えている
//     ・件数の字「今 / 全部」が、状態の当たりの数と同じ

const box = ([x, y, w, h]) => ({ x, y, w, h });
const hits = (b, [x, y]) => x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h;
const span = (a) => `[${[a.x, a.y, a.w, a.h].map((v) => Math.round(v * 10) / 10).join(', ')}]`;

/**
 * サイドバーの検索の結果の一覧の約束の破れ（文の配列）。
 * 状態（rows・名前の枠）と描いた物（要素・字）は別々の命令で読むので、その間に一覧が入れ替わる（保存の後の読み直しは
 * 裏で入る）と、食い違って見える。破れがあれば数コマ待って読み直し、続けて同じ破れがあるものだけを返す
 */
export async function searchListProblems(app, s = null) {
  const first = await searchListOnce(app, s);
  if (!first.length) return first;
  for (let i = 0; i < 5; i++) await app.send('frame');
  const again = new Set(await searchListOnce(app, null));
  return first.filter((p) => again.has(p));
}

async function searchListOnce(app, s) {
  s ??= await app.state();
  const out = [];
  if (!s.search || s.share?.sharing) return out;
  const vp = (await app.elements('side-blank')).find((e) => e.id === 'side-blank' && e.visible);
  if (!vp) return out;
  const v = box(vp.visible);
  const memoOrder = new Map(s.rows.filter((r) => r.startsWith('memo:')).map((r, i) => [r.slice(5), i]));
  // 描いた行（要素の枠。一覧の見えている所に掛かるもの）。名前（row:memo:… など）は、名前の枠の上の端が同じ所にある物を当てる。
  //   名前の枠は行の中に重ねた物で、帳面の行の下の罫（shape::row_rule）を含まないので、並びと隙間は要素の枠で見る
  const named = Object.entries(s.targets).filter(([k]) => /^row:(memo|dir|file):/.test(k));
  const rows = (await app.elements(''))
    .filter((e) => /^(memo|dir|file)-\d+$/.test(e.id))
    .map((e) => ({ id: e.id, ...box(e.bounds) }))
    .filter((r) => r.h > 0 && r.y + r.h > v.y + 0.5 && r.y < v.y + v.h - 0.5)
    .map((r) => ({ ...r, name: named.find(([, b]) => Math.abs(b[1] - r.y) < 2 && Math.abs(b[0] - r.x) < 2)?.[0] ?? r.id }))
    .sort((a, b) => a.y - b.y);
  if (!rows.length) return out;
  for (let k = 0; k + 1 < rows.length; k++) {
    const [a, b] = [rows[k], rows[k + 1]];
    const gap = b.y - (a.y + a.h);
    if (gap > 1) out.push(`検索の結果: ${a.name} と ${b.name} の間に ${gap.toFixed(1)}px の隙間`);
    if (gap < -1) out.push(`検索の結果: ${a.name} と ${b.name} が ${(-gap).toFixed(1)}px 重なる`);
  }
  // メモの行が、一致したメモの並びの一続きか
  const drawn = rows.filter((r) => r.name.startsWith('row:memo:')).map((r) => memoOrder.get(r.name.slice('row:memo:'.length)));
  if (drawn.some((i) => i === undefined)) out.push('検索の結果: 一致していないメモの行を描いた');
  for (let k = 0; k + 1 < drawn.length; k++) {
    if (drawn[k + 1] !== drawn[k] + 1) {
      out.push(`検索の結果: 一致したメモの ${drawn[k]} 番目の次に ${drawn[k + 1]} 番目を描いた（途中が抜けた・並びが違う）`);
      break;
    }
  }
  // 下の空き
  const last = rows.at(-1);
  const lastMemo = memoOrder.size - 1;
  if (last.y + last.h < v.y + v.h - 2 && drawn.length && drawn.at(-1) !== lastMemo) {
    out.push(`検索の結果: 一覧の下に ${(v.y + v.h - last.y - last.h).toFixed(0)}px の空きがあるのに、最後のメモ（${lastMemo} 番目）を描いていない（描いた最後は ${drawn.at(-1)} 番目）`);
  }
  // 字
  const p = await app.painted(v);
  // 一覧の上に重なる物（吹き出しと、右下の知らせ。窓が狭いと知らせがサイドバーに掛かる。2026-12-26、種 1226）
  const over = [...(await app.elements('tooltip:')), ...(await app.elements('toast'))];
  const tips = over.filter((e) => e.visible).map((e) => box(e.visible));
  const glyphs = p.glyphs
    .filter((g) => g.font && g.visible)
    .map((g) => ({ ...box(g.visible), t: g.font.text, size: g.font.size }))
    .filter((g) => !tips.some((t) => hits(t, [g.x + g.w / 2, g.y + g.h / 2])));
  for (const g of glyphs) {
    const c = [g.x + g.w / 2, g.y + g.h / 2];
    const row = rows.find((r) => c[1] >= r.y && c[1] <= r.y + r.h);
    if (!row) {
      // 一覧の先頭の上の札（ブロックの「一覧」）などは一覧の外。行の高さの範囲に無い字だけを、行の外とする
      if (c[1] >= rows[0].y && c[1] <= last.y + last.h) out.push(`検索の結果: 字 ${JSON.stringify(g.t ?? '')} ${span(g)} がどの行にも無い`);
      continue;
    }
    if (g.x + g.w > row.x + row.w + 1) out.push(`検索の結果: 字 ${JSON.stringify(g.t ?? '')} ${span(g)} が行 ${row.name} の右の端からはみ出す`);
  }
  for (let a = 0; a < glyphs.length; a++) {
    for (let b = a + 1; b < glyphs.length; b++) {
      const [g, h] = [glyphs[a], glyphs[b]];
      const o = Math.max(0, Math.min(g.x + g.w, h.x + h.w) - Math.max(g.x, h.x)) * Math.max(0, Math.min(g.y + g.h, h.y + h.h) - Math.max(g.y, h.y));
      if (o > 0.5 * Math.min(g.w * g.h, h.w * h.h) && o > 4) {
        out.push(`検索の結果: 字 ${JSON.stringify(g.t ?? '')} ${span(g)} と ${JSON.stringify(h.t ?? '')} ${span(h)} が重なる`);
        a = glyphs.length;
        break;
      }
    }
  }
  // フォルダの行の件数（右の端の小さい字の数字）
  for (const r of rows.filter((r) => r.name.startsWith('row:dir:'))) {
    const own = glyphs.filter((g) => hits(r, [g.x + g.w / 2, g.y + g.h / 2]));
    const small = Math.min(...own.map((g) => g.size));
    const digits = own.filter((g) => g.size === small && /\d/.test(g.t ?? '')).sort((a, b) => a.x - b.x).map((g) => g.t).join('');
    if (!digits) continue;
    const dir = r.name.slice('row:dir:'.length);
    const want = [...memoOrder.keys()].filter((f) => f.startsWith(`${dir}/`)).length;
    if (Number(digits) !== want) out.push(`検索の結果: フォルダ ${dir} の件数が ${digits}、一致したメモは ${want}`);
  }
  return out;
}

/** 本文の中の検索（Ctrl+F）の約束の破れ（文の配列） */
export async function findProblems(app, s = null) {
  s ??= await app.state();
  const out = [];
  const f = s.editing?.find;
  if (!f || !s.doc) return out;
  // 件数の字（「今 / 全部」。当たりが無ければ「0 / 0」など）
  //   painted は枠に掛かる字を全部返すので、小窓の後ろの本文の字も入る。小窓の地（件数の所を覆う不透明の四角のうち
  //   いちばん上）より後に描いた字だけを読む
  const p = await app.painted('#find-count').catch(() => null);
  const at = (await app.bounds('#find-count'))?.bounds;
  const covers = (q) => at && q.background?.endsWith('ff') && q.bounds[0] <= at[0] + 1 && q.bounds[1] <= at[1] + 1 && q.bounds[0] + q.bounds[2] >= at[0] + at[2] - 1 && q.bounds[1] + q.bounds[3] >= at[1] + at[3] - 1;
  const floor = Math.max(-1, ...(p?.quads ?? []).filter(covers).map((q) => q.order));
  const text = p ? p.glyphs.filter((g) => g.font && g.order > floor).sort((a, b) => a.bounds[0] - b.bounds[0]).map((g) => g.font.text).join('') : '';
  const nums = text.match(/\d+/g)?.map(Number) ?? [];
  if (f.count > 0 && f.current !== null && (nums.length < 2 || nums[0] !== f.current + 1 || nums[1] !== f.count)) {
    out.push(`本文の中の検索: 件数の字「${text}」が、当たり ${f.current + 1} / ${f.count} と違う`);
  }
  if (f.current === null || f.count === 0) return out;
  // 選んだ当たりが見えている（選択の頭の字の所が、本文の欄の中にある）
  const head = s.doc.selection[1];
  const pt = await app.point(head);
  const main = (await app.bounds('#main'))?.visible;
  const line = s.doc.text.slice(0, head).split('\n').length;
  if (!pt) out.push(`本文の中の検索: 選んだ当たり（${f.current + 1} / ${f.count}、${line} 行目）の行を描いていない（画面がそこまで流れていない）`);
  else if (main && (pt.y < main[1] - 1 || pt.y + pt.h > main[1] + main[3] + 1)) out.push(`本文の中の検索: 選んだ当たり（${f.current + 1} / ${f.count}、${line} 行目）が本文の欄の外（y ${pt.y.toFixed(0)}）`);
  return out;
}
