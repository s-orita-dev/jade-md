// 字の突き合わせの比べ方（純粋な関数。tools/parity-text.test.mjs が確かめる）。
//   見るのは文言だけ: Electron 版が画面に出す文字が、jade-rs の同じ場面の画面のどこかに出ているか。位置・色・大きさ・字体は見ない
//   （2026-12-21 に見た目を Electron 版から離した。文言と動きは合わせる。CLAUDE.md）

// 空白を除いた文字（空白は、描いた字の記録に出ない）
export const squash = (s) => s.replace(/[\s​﻿]+/g, '');

// 後から描いた不透明な四角が真ん中を覆う字は、見えていないので除く（ダイアログの後ろの画面の字など）
export function visibleGlyphs(glyphs, quads) {
  const solid = quads.filter((q) => q.background && parseInt(q.background.slice(7, 9) || 'ff', 16) >= 0xfa);
  return glyphs.filter((g) => {
    // 切り抜かれて見えない字・透明な字（乗せたときだけ出すボタンなど）
    if (g.visible[2] <= 0 || g.visible[3] <= 0 || g.color?.endsWith('00')) return false;
    const x = g.visible[0] + g.visible[2] / 2;
    const y = g.visible[1] + g.visible[3] / 2;
    return !solid.some((q) => q.order > g.order && x >= q.visible[0] && x <= q.visible[0] + q.visible[2] && y >= q.visible[1] && y <= q.visible[1] + q.visible[3]);
  });
}

// 描いた字を、横に続くかたまりの文字にする（記録は字の絵ごとに並ぶので、描いた順は使えない）。左から見て、すぐ左のかたまりの続きに
//   なる字をつなぐ。枠は字の絵の枠で、「ッ」「。」「-」などは真ん中の高さがずれるので、高さは字の大きさの 0.55 倍まで許し、
//   かたまりの高さは、背の高い字で決める。間が字の大きさの 0.8 倍より空けば、別のかたまり（表の隣の列など。
//   全角の「（」は、絵の左が半分ほど空く）
export function runsOf(glyphs) {
  const items = glyphs
    .filter((g) => g.font?.text && squash(g.font.text))
    .map((g) => ({ t: squash(g.font.text), x: g.bounds[0], r: g.bounds[0] + g.bounds[2], y: g.bounds[1] + g.bounds[3] / 2, tall: g.bounds[3] >= 0.6 * g.font.size, size: g.font.size }))
    .sort((a, b) => a.x - b.x);
  const runs = [];
  for (const g of items) {
    let best = null;
    for (const r of runs) {
      const size = Math.max(g.size, r.size);
      const gap = g.x - r.r;
      const dy = Math.abs(g.y - r.y);
      if (gap > 0.8 * size || gap < -0.5 * size || dy > 0.55 * size) continue;
      if (!best || dy < best.dy) best = { r, dy };
    }
    if (!best) {
      runs.push({ text: g.t, r: g.r, y: g.y, tall: g.tall, size: g.size });
      continue;
    }
    const r = best.r;
    r.text += g.t;
    r.r = Math.max(r.r, g.r);
    r.size = g.size;
    if (g.tall || !r.tall) r.y = g.y;
    r.tall ||= g.tall;
  }
  return runs.map((r) => r.text);
}

// 「…」の前に、これだけの字が合っていれば、切れて出ているとみなす（1・2 字だと、別の切れた文字に当たりやすい）
const ELLIPSIS_MIN = 3;

// 文字 want（空白を除いた物）が、かたまり runs のどこかに出ているか。
//   - 折り返しの場所は、両方の版で違ってよい: かたまりの終わりまで合えば、続きは別のかたまりの頭から探す
//   - 「…」で切れていてもよい（狭い欄。切れた後の字は見えないので、確かめられない）
export function appears(want, runs) {
  if (runs.some((r) => r.includes(want))) return true;
  const tried = new Set(); // 調べた続きの位置
  const from = (at) => {
    if (tried.has(at)) return false;
    tried.add(at);
    for (const r of runs) {
      for (let p = r.indexOf(want[at]); p >= 0; p = at ? -1 : r.indexOf(want[at], p + 1)) {
        if (at && p > 0) break; // 続きは、かたまりの頭から
        let n = 0;
        while (at + n < want.length && r[p + n] === want[at + n]) n++;
        if (at + n === want.length) return true;
        if (r[p + n] === '…' && at + n >= ELLIPSIS_MIN) return true;
        if (p + n === r.length && from(at + n)) return true;
      }
    }
    return false;
  };
  return from(0);
}

// 場面ごとに、Electron 版に出ていて jade-rs に出ていない文字: [{ scene, text, where }]（同じ場面の同じ文字は 1 つにまとめる）
export function missingTexts(E, G) {
  const out = [];
  for (const [scene, { texts }] of Object.entries(E)) {
    const g = G[scene];
    if (!g) throw new Error(`jade-rs の書き出しに場面「${scene}」がありません`);
    const runs = g.frames.flatMap((f) => runsOf(visibleGlyphs(f.glyphs, f.quads)));
    const seen = new Set();
    for (const t of texts) {
      const want = squash(t.text);
      if (!want || seen.has(want)) continue;
      seen.add(want);
      if (!appears(want, runs)) out.push({ scene, text: want, where: t.where });
    }
  }
  return out;
}

// ---------- 出ていなくてよい文字の表（docs/parity-text.tsv） ----------
export const COLUMNS = ['場面', '文字', '分け方', '理由'];
// 分け方: 作り直し（2026-12-21 に消すと決めた物）・わざと違える（ほかに決めた違い）・
//   後に回す（まだ無いが、後で足すと決めた物）・道具（画面には出ているが、この道具では読めない物）
export const KINDS = ['作り直し', 'わざと違える', '後に回す', '道具'];

export function parseTable(tsv) {
  const [head, ...lines] = tsv.replace(/^﻿/, '').split(/\r?\n/);
  if (head !== COLUMNS.join('\t')) throw new Error(`表の見出しが違います: ${head}`);
  const seen = new Set();
  return lines.flatMap((l, i) => {
    if (!l) return [];
    const line = i + 2;
    const c = l.split('\t');
    if (c.length !== COLUMNS.length) throw new Error(`${line} 行目: 列が ${COLUMNS.length} つではありません`);
    const [scene, text, kind, reason] = c;
    if (!text || text === '*') throw new Error(`${line} 行目: 文字が空か * です（何が抜けても通ってしまう）`);
    if (!KINDS.includes(kind)) throw new Error(`${line} 行目: 分け方「${kind}」は ${KINDS.join('・')} のどれでもありません`);
    if (!reason.trim()) throw new Error(`${line} 行目: 理由がありません`);
    const key = `${scene}\t${text}`;
    if (seen.has(key)) throw new Error(`${line} 行目: 同じ行が 2 つあります: ${scene} ${text}`);
    seen.add(key);
    return [{ line, scene, text, kind, reason }];
  });
}

// 表に照らす: unknown は表に無い抜け、stale はどの抜けにも当たらなかった行（出るようになったので、行を消す）。場面の * は全部の場面
export function applyTable(missing, rows) {
  const used = new Set();
  const unknown = missing.filter((m) => {
    const hit = rows.filter((r) => (r.scene === '*' || r.scene === m.scene) && r.text === m.text);
    hit.forEach((r) => used.add(r));
    return !hit.length;
  });
  return { unknown, stale: rows.filter((r) => !used.has(r)) };
}
