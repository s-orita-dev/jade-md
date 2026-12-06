// 字の突き合わせ（tools/parity-text）の比べ方。Electron 版の書き出し（electron.cjs）と jade-gpui の書き出し（gpui.mjs）を、
//   場面ごとに比べ、違いの一覧を返す。どれも純粋な関数（tools/parity-text.test.mjs が確かめる）。
//
//   字: Electron 版の字の箱（text node の 1 行・入力欄・::before/::after の飾り）ごとに、jade-gpui の字のうち、箱のまわり
//     （上下 DY・左右 DX）にあって、行に並べたときに箱の文字が出る並びを探す（文字で合わせる）。字が切れて「…」になる所のために、
//     頭の 6 割が合えばよい。近くに無ければ上下 FAR_DY まで広げ、そこでの候補が 1 つだけなら取る（how: 'far'。2 つ以上なら、
//     どれが相手か分からないので取らない）。1 字の箱は、左右のずれを DX_ONE まで（別の同じ字を取り違えやすい）。
//     文字を持たない字（text_system/line.rs を通らない字。今はアイコンの絵だけ）とは合わせない。
//     合った並びの、いちばん多い（色・太さ・大きさ・斜体・字体）と比べる。
//   アイコン: Electron 版の svg の箱の中の、文字の無い字（GPUI のアイコンは字の絵）の、いちばん多い色と比べる。
//   箱: Electron 版の、地か枠の線のある要素の箱と、四隅が BOX_TOL の中で合う GPUI の四角の、地と線の色を比べる。
//     同じ枠の四角に地が無ければ、箱の真ん中に見えている下の地（GPUI は、親と同じ色の地を描かない）と比べる。
//   字が見つからない・アイコン・箱の相手が見つからないのは、違いにしない（文の違い・並べ方の違いのことが多く、
//     それは文字列の突き合わせと撮り比べの道具が見る。数と一覧だけ出す）。

export const DY = 24;
export const DX = 48;
// 文字で合わせるときに、近くで見つからなければ広げる上下の幅（両方の版で、流した量・並びの位置がずれる所のため）
export const FAR_DY = 160;
// 1 字の箱で見る左右のずれ
export const DX_ONE = 8;
export const BOX_TOL = 3;
// 色は 0〜255 の各成分で 1、不透明度で 0.02 まで同じとみなす
const COLOR_TOL = 1;
const ALPHA_TOL = 0.02;

// '#rrggbbaa' → [r, g, b, a(0〜1)]
export const parseHex = (s) => [parseInt(s.slice(1, 3), 16), parseInt(s.slice(3, 5), 16), parseInt(s.slice(5, 7), 16), s.length >= 9 ? parseInt(s.slice(7, 9), 16) / 255 : 1];
// [r, g, b, a] → '#rrggbb' か '#rrggbb@0.55'
export const showColor = (c) => {
  const hex = '#' + c.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
  return c[3] < 0.995 ? `${hex}@${(+c[3]).toFixed(2)}` : hex;
};
export const sameColor = (a, b) => Math.max(...[0, 1, 2].map((k) => Math.abs(a[k] - b[k]))) <= COLOR_TOL && Math.abs(a[3] - b[3]) <= ALPHA_TOL;

const center = (b) => [b[0] + b[2] / 2, b[1] + b[3] / 2];
const inRect = ([x, y], r) => x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h;
const norm = (s) => (s ?? '').replace(/\s+/g, '');
const mode = (list) => {
  const m = new Map();
  for (const v of list) m.set(v, (m.get(v) ?? 0) + 1);
  return [...m.entries()].sort((a, b) => b[1] - a[1])[0]?.[0];
};

// 見えている字だけにする: 後から描いた（order の大きい）不透明な四角が、字の真ん中を覆っていれば除く
//   （GPUI の描いた物の記録には、上に重なった物に隠れた字も入る。Electron 版の書き出しは、上に重なった物の下の字を除いている）
export function visibleGlyphs(glyphs, quads) {
  const covers = quads.filter((q) => q.background && q.background.endsWith('ff'));
  return glyphs.filter((g) => {
    const c = center(g.visible ?? g.bounds);
    return !covers.some((q) => q.order > g.order && inRect(c, { x: q.visible[0], y: q.visible[1], w: q.visible[2], h: q.visible[3] }));
  });
}

// Electron 版の箱の道（where）から分かる役。同じ字が 2 か所に出る所（タブの名前と、その下の場所の行のメモの名前。R195 の並び）で、
//   役の字で当てる。GPUI の字の役は、書き出し（gpui.mjs の roleOf）が、字の真ん中がどの要素（タブ・場所の行）の中にあるかで付ける
export const ROLES = [
  ['tab', /div\.tab\b/],
  ['path', /#cmd-crumb\b/],
];
export function roleOfItem(item) {
  return ROLES.find(([, re]) => re.test(item.where ?? ''))?.[0] ?? null;
}

// 字の箱 item に合う、GPUI の字の並びを探す（文字で）。返す値: { glyphs, how: 'text' | 'far' } か null
//   役の分かる箱は、その役の字があれば、その役の字の中だけで探す（役の付いていない書き出しは、前のとおり全部の字で）
export function matchText(item, all) {
  const role = roleOfItem(item);
  const glyphs = role && all.some((g) => g.role === role) ? all.filter((g) => g.role === role) : all;
  const near = textCandidates(item, glyphs, DY);
  if (near.length) return { glyphs: near.sort((x, y) => x.cost - y.cost)[0].glyphs, how: 'text' };
  if (norm(item.text).length < 2) return null;
  const far = textCandidates(item, glyphs, FAR_DY);
  return far.length === 1 ? { glyphs: far[0].glyphs, how: 'far' } : null;
}

// 箱のまわり（上下 dy）で、行に並べたときに箱の文字（か、その頭の 6 割以上）が出る所の一覧（いちばん長く合った物だけ）。
//   返す値: [{ glyphs, cost }]
function textCandidates(item, glyphs, dy) {
  const target = norm(item.text);
  if (!target) return [];
  const field = item.kind === 'input' || item.kind === 'placeholder';
  const dx = [...target].length === 1 ? DX_ONE : DX;
  const area = { x: item.x - dx, y: item.y - dy, w: item.w + dx * 2, h: item.h + dy * 2 };
  const near = glyphs.filter((g) => g.font?.text != null && inRect(center(g.bounds), area));
  // 行に分ける（字の真ん中の高さが、字の大きさの半分の中。字の枠は墨の所の枠なので、「。」のような小さい字は真ん中がずれる）
  const rows = [];
  for (const g of [...near].sort((p, q) => center(p.bounds)[1] - center(q.bounds)[1])) {
    const cy = center(g.bounds)[1];
    const row = rows.find((r) => Math.abs(r.cy - cy) <= Math.max(4, g.font.size / 2));
    if (row) row.glyphs.push(g);
    else rows.push({ cy, glyphs: [g] });
  }
  const want = [...target];
  const minLen = Math.max(1, Math.ceil(want.length * 0.6));
  for (let len = want.length; len >= minLen; len--) {
    const found = [];
    for (const row of rows) {
      const line = row.glyphs.sort((p, q) => p.bounds[0] - q.bounds[0]);
      for (let i = 0; i + len <= line.length; i++) {
        if (!want.slice(0, len).every((ch, k) => line[i + k].font.text === ch)) continue;
        const part = line.slice(i, i + len);
        // 入力欄は、箱が字より広いので、左端は見ない
        const cost = (field ? 0 : Math.abs(part[0].bounds[0] - item.x)) + Math.abs(row.cy - (item.y + item.h / 2));
        found.push({ glyphs: part, cost });
      }
    }
    if (found.length) return found;
  }
  return [];
}

// 字の並びの、いちばん多い（色・太さ・大きさ・斜体・字体）
export function glyphStyle(glyphs) {
  return JSON.parse(mode(glyphs.map((g) => JSON.stringify({ color: g.color, weight: g.font.weight, size: g.font.size, italic: g.font.italic, family: g.font.family }))));
}

// Electron 版の字の箱と、GPUI の字の形の違い（[{ prop, electron, gpui }]）
// 日本語の字を持つ字体の名前（Electron 版の CSS の字体の並びに出る物。英字だけの Cascadia・Consolas・Segoe UI などは当たらない）
export const JA_FONT = /Gothic|Mincho|Meiryo|^Yu |BIZ |Noto Sans (JP|CJK)|Noto Serif (JP|CJK)|Source Han|HackGen|PlemolJP|UDEV|Firge|M PLUS|Zen |游|ゴシック|明朝|メイリオ/;
// 日本語の字: かな・漢字・日本語の約物（、。「」）・全角の英数字と記号。… — → などの記号は入れない（英字の字体で描くか、日本語の
//   字体で描くかは、本当の差。字の突き合わせの合わせ方の追いレビューの細かい 5）
const JA_CHAR = /[\u3000-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff\uff00-\uffef]/;

//   glyphs（合った jade-rs の字）があれば、字体は 1 字ずつ見る: 日本語の字（JA_CHAR）は、Electron 版の字体の並び（item.families。
//   CSS の font-family の全部）のうち日本語を持つ最初の字体で描かれていれば同じ。それ以外の字（英数字・記号）は、並びの頭の字体で
//   なければ違い。Electron 版の書き出しは頭の名前しか持たず、jade-rs は実際に描いた字体を持つので、等幅の並びの中の日本語
//   （BIZ UDGothic）が字体の違いになった（コードブロックの「// コメント」）
export function textDiffs(item, style, glyphs = null) {
  const out = [];
  const gc = parseHex(style.color);
  if (!sameColor(item.color, gc)) out.push({ prop: '色', electron: showColor(item.color), gpui: showColor(gc) });
  if (style.weight !== item.weight) out.push({ prop: '太さ', electron: String(item.weight), gpui: String(style.weight) });
  if (Math.abs(style.size - item.size) > 0.3) out.push({ prop: '大きさ', electron: String(item.size), gpui: String(+style.size.toFixed(2)) });
  if (style.italic !== item.italic) out.push({ prop: '斜体', electron: String(item.italic), gpui: String(style.italic) });
  //   日本語を持つ字体は、並びのうち最初の物（JA_FONT で名前から見分ける）だけ。並びのどこかにあるだけでは同じとしない
  //   （頭が日本語を持つ BIZ UDPGothic の並びで、jade-rs が Yu Gothic UI で描いた差を見逃さないように）
  const jaFamily = (item.families ?? []).find((f) => JA_FONT.test(f));
  const familyOk = (g) => g.font.family === item.family || (JA_CHAR.test(g.font.text ?? '') && g.font.family === jaFamily);
  //   字があれば 1 字ずつ見る（いちばん多い字体だけ見ると、英字の並びの中の記号 1 字の字体の違いが隠れる）
  const sameFamily = glyphs?.length > 0 ? glyphs.every(familyOk) : style.family === item.family;
  if (!sameFamily) out.push({ prop: '字体', electron: item.family, gpui: style.family });
  return out;
}

// アイコンの箱に合う、GPUI の文字の無い字（アイコンの絵）の、いちばん多い色。無ければ null
//   役（タブ・場所の行。roleOfItem）の分かるアイコンは、同じ役の絵だけで当てる（前のタイトルバーのパンくずの点の所に、
//   タブの段の絵が来ても、そちらと比べない。追いレビューの細かい 2）
export function iconColor(icon, glyphs) {
  const area = { x: icon.x - 4, y: icon.y - 4, w: icon.w + 8, h: icon.h + 8 };
  // 役の付いていない前の書き出しは、前のとおり全部の絵で当てる（matchText と同じ）
  const role = roleOfItem(icon);
  const byRole = role && glyphs.some((g) => g.role === role);
  const inside = glyphs.filter((g) => !g.font && inRect(center(g.bounds), area) && (!byRole || g.role === role));
  return inside.length ? mode(inside.map((g) => g.color)) : null;
}

// 中に字のある箱 box の相手を、中の字で探す。Electron 版の箱の中の（真ん中が箱の中にある）字の最初の物を、字の合わせ方
//   （matchText。遠くでも 1 つだけなら取る）で jade-rs の字に合わせ、その字の真ん中を含み、幅と高さが BOX_TOL の中で同じ四角の
//   左上を返す（{ x, y }）。中に字が無い・字が見つからない・その字を含む同じ大きさの四角が無ければ null（位置で組む）。
//   近く（上下 DY）に同じ字を持つ同じ大きさの四角が 2 つ以上あっても null（並んだ「削除」など。行が 1 つずれると、字で組むと隣の行の
//   箱と取り違えるため。字の突き合わせの合わせ方の追いレビューの細かい 3）
export function boxByText(box, texts, glyphs, quads) {
  const inside = (t) => {
    const cx = t.x + t.w / 2;
    const cy = t.y + t.h / 2;
    return cx >= box.x && cx <= box.x + box.w && cy >= box.y && cy <= box.y + box.h;
  };
  const t = texts.find((t) => norm(t.text) && inside(t));
  if (!t) return null;
  const m = matchText(t, glyphs);
  if (!m) return null;
  // 字 g の真ん中を含み、箱と同じ大きさの四角
  const holders = (g) => {
    const [cx, cy] = center(g.bounds);
    return quads.filter((q) => {
      const [x, y, w, h] = q.bounds;
      return cx >= x && cx <= x + w && cy >= y && cy <= y + h && Math.abs(w - box.w) <= BOX_TOL && Math.abs(h - box.h) <= BOX_TOL;
    });
  };
  const nearHolders = new Set(textCandidates(t, glyphs, DY).flatMap((c) => holders(c.glyphs[0]).map((q) => q.bounds.join(','))));
  if (nearHolders.size > 1) return null;
  const q = holders(m.glyphs[0])
    // 同じ大きさの四角がいくつかあれば、Electron 版の箱に近い物
    .sort((a, b) => Math.hypot(a.bounds[0] - box.x, a.bounds[1] - box.y) - Math.hypot(b.bounds[0] - box.x, b.bounds[1] - box.y))[0];
  return q ? { x: q.bounds[0], y: q.bounds[1] } : null;
}

// 箱に、四隅が BOX_TOL の中で合う GPUI の四角（同じ所に重なる物はみな。描いた順）。無ければ空
export function matchBox(box, quads) {
  return quads
    .filter((q) => {
      const [x, y, w, h] = q.bounds;
      const d = [Math.abs(x - box.x), Math.abs(y - box.y), Math.abs(x + w - box.x - box.w), Math.abs(y + h - box.y - box.h)];
      return Math.max(...d) <= BOX_TOL;
    })
    .sort((a, b) => a.order - b.order);
}

const alphaOf = (hex) => (hex ? parseHex(hex)[3] : 0);

// 箱と、GPUI の四角（same: 同じ枠の四角。all: 場面の四角のすべて）の色の違い
export function boxDiffs(box, same, all) {
  const out = [];
  if (box.bg) {
    // 同じ枠の四角のうち、地のある上の物。無ければ、箱の真ん中に見えている下の地（不透明な四角のうち上の物）
    const own = same.filter((q) => alphaOf(q.background) > 0).at(-1);
    const c = center([box.x, box.y, box.w, box.h]);
    const under = all
      .filter((q) => alphaOf(q.background) >= 0.99 && inRect(c, { x: q.visible[0], y: q.visible[1], w: q.visible[2], h: q.visible[3] }))
      .sort((a, b) => a.order - b.order)
      .at(-1);
    const q = own ?? (box.bg[3] >= 0.99 ? under : null);
    const g = q ? parseHex(q.background) : null;
    if (!g || !sameColor(box.bg, g)) out.push({ prop: '地', electron: showColor(box.bg), gpui: g ? showColor(g) + (own ? '' : '（下の地）') : 'なし' });
  }
  if (box.border) {
    const q = same.filter((x) => Math.max(...(x.border_widths ?? [0])) > 0).at(-1);
    const g = q ? parseHex(q.border_color) : null;
    if (!g || !sameColor(box.border, g)) out.push({ prop: '線', electron: showColor(box.border), gpui: g ? showColor(g) : 'なし' });
  }
  return out;
}

// 撮った拡大率が決めた拡大率（common.cjs の SCALE）でない場面（両方の版の、場面ごと）。返す値: 文の一覧。
//   画面の拡大率（125%・100%）で字の位置の刻みが変わり、字が見つかる・見つからないが入れ替わって、同じコミットで
//   表に無い違いが出たり消えたりした（2026-12-02）。決め打ちが効かずに撮った回を、黙って比べないため
export function scaleProblems(E, G, want) {
  const out = [];
  // 場面は両方の版の和（jade-rs の側にだけある場面も見る）
  for (const scene of new Set([...Object.keys(E), ...Object.keys(G)])) {
    for (const [side, data] of [['Electron 版の', E[scene]], ['jade-rs の', G[scene]]]) {
      const got = data?.scale;
      if (got !== want) out.push(`${scene}: ${side}拡大率 ${got ?? 'なし'}（${want} で撮る）`);
    }
  }
  return out;
}

// 対象の名前（違いの一覧と表で使う）: 字は文字、アイコン・箱は要素の場所（Electron 版の祖先の終わりの 2 つ）
const subjectOf = (item) => (item.text != null ? norm(item.text).slice(0, 24) : item.where.split(' > ').slice(-2).join(' > '));

// Electron 版の物の区域（Electron 版の祖先の道 where で決める）。区域ごとに、jade-rs の並びが全体で動くことがある
//   （R195: アプリバーと左端の列を無くし、サイドバー・本文が左へ、上へ動いた）
export const REGIONS = [
  ['top', /#titlebar|nav#rail|#rail\b|div\.tb-actions|#win-controls|#cmd\b/],
  ['tabs', /div\.topbar|div\.tabbar|div\.tab\b/],
  ['info', /#infopanel/],
  ['status', /div\.e-status\b/],
  // お知らせは窓の下の真ん中に出て、本文と一緒には動かない（本文のずれでずらすと、閉じるの絵が見つからなかった）
  ['toast', /#toast|toast-/],
  // サイドバーは、欄ごとに縦のずれが違う（一番上の段・歯車の行が入り、欄の高さの分け方が変わる）ので、欄ごとに測る
  ['side-status', /#statuspane/],
  ['side-tag', /#tagpane/],
  ['side-fav', /#favpane/],
  ['side-head', /#searchrow|#search\b|#btn-sort|#btn-new/],
  ['side-list', /ul#list|#list-/],
  ['side', /aside#sidebar/],
];
export function regionOf(where) {
  return REGIONS.find(([, re]) => re.test(where ?? ''))?.[0] ?? 'body';
}
// ---- 区域のずれの表（docs/parity-text-offsets.tsv） ----
//   列: 組（* はどれでも）・場面（* はどれでも。終わりの * は前方一致）・区域（REGIONS の名前か body）・ずれ（'Δx -47〜-41・Δy -18〜-12'。
//     位置の行と同じ幅）・理由。測った区域のずれ（regionOffsets）が、当たる行の幅を出た・当たる行が無いのに 3px を超えてずれたら落とす
//     （区域ごと全部が動く不具合は、字で測ったずれも動き、ずらした所から見る箱は違いにならないため。追いレビューの大事 1）。
//     字・アイコン・四隅の箱をずらして当てるのは、測ったずれが当たる行の幅に入っている区域だけ
export const OFFSET_COLUMNS = ['組', '場面', '区域', 'ずれ', '理由'];
export function parseOffsets(tsv) {
  const lines = tsv.split(/\r?\n/);
  const head = lines[0].split('\t');
  if (OFFSET_COLUMNS.some((c, i) => head[i] !== c)) throw new Error(`区域のずれの表の見出しが ${OFFSET_COLUMNS.join(' / ')} ではありません`);
  const rows = [];
  lines.slice(1).forEach((line, i) => {
    if (!line.trim()) return;
    const c = line.split('\t');
    if (c.length !== OFFSET_COLUMNS.length) throw new Error(`区域のずれの表の ${i + 2} 行目: 列が ${c.length} 個です（${OFFSET_COLUMNS.length} 個）`);
    if (!c[4].trim()) throw new Error(`区域のずれの表の ${i + 2} 行目: 理由がありません`);
    if (!parsePosition(c[3])) throw new Error(`区域のずれの表の ${i + 2} 行目: ずれ「${c[3]}」は「Δx 下〜上・Δy 下〜上」の形にします`);
    rows.push({ line: i + 2, config: c[0], scene: c[1], region: c[2], range: c[3], reason: c[4] });
  });
  return rows;
}
const offsetRowOf = (config, scene, region, rows) => rows.find((r) => fits(r.config, config) && fits(r.scene, scene) && r.region === region);
const moved = ([dx, dy]) => Math.abs(dx) > BOX_TOL || Math.abs(dy) > BOX_TOL;
// 測った区域のずれが、表の幅に入っているか（当たりが少なく測れない区域は null）
const offsetFits = (config, scene, region, o, rows) => {
  if (!o || o[2] < OFFSET_MIN) return null;
  const row = offsetRowOf(config, scene, region, rows);
  return row ? inPosition(row.range, `Δx ${o[0]}・Δy ${o[1]}`) : !moved(o);
};
// 表に照らした区域のずれの破れ（文の一覧）。offsetsByScene は compareScenes の offsets
// 使われた区域のずれの表の行の番号（当たりが OFFSET_MIN 以上で測れた場面・区域に当たった行）。全部の組を回したとき、どれにも使われ
//   なかった行（場面・区域が無くなった・当たりが減った）は残さない（既知の違いの表の「当たらなかった表の行」と同じ。追いレビューの細かい 3）
export function offsetRowsUsed(config, offsetsByScene, rows) {
  const used = new Set();
  for (const [scene, by] of Object.entries(offsetsByScene)) {
    for (const [region, o] of Object.entries(by)) {
      if (o[2] < OFFSET_MIN) continue;
      const row = offsetRowOf(config, scene, region, rows);
      if (row) used.add(row.line);
    }
  }
  return used;
}
export function offsetProblems(config, offsetsByScene, rows) {
  const out = [];
  for (const [scene, by] of Object.entries(offsetsByScene)) {
    for (const [region, o] of Object.entries(by)) {
      if (offsetFits(config, scene, region, o, rows) !== false) continue;
      const row = offsetRowOf(config, scene, region, rows);
      out.push(
        row
          ? `${scene} の区域 ${region} のずれ Δx ${o[0]}・Δy ${o[1]}（当たり ${o[2]}）が、区域のずれの表の ${row.line} 行目の幅（${row.range}）を出た`
          : `${scene} の区域 ${region} が Δx ${o[0]}・Δy ${o[1]}（当たり ${o[2]}）ずれた（区域のずれの表に行が無い）`,
      );
    }
  }
  return out;
}

// 区域のずれを信じるのに要る、字で当たった物の数
export const OFFSET_MIN = 3;
const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2;
};
// 字で当たった物（2 字以上・入力欄でない）の、区域ごとのずれ（jade-rs − Electron 版。字の左の端と、行の真ん中の高さ）の中央値。
//   返す値: { 区域: [dx, dy, 数] }（数が OFFSET_MIN 未満の区域も、数を見せるために入れる）
export function regionOffsets(pairs) {
  const by = {};
  for (const { item, glyphs } of pairs) {
    if ([...norm(item.text)].length < 2 || item.kind === 'input' || item.kind === 'placeholder') continue;
    const cy = glyphs.reduce((s, g) => s + center(g.bounds)[1], 0) / glyphs.length;
    (by[regionOf(item.where)] ??= []).push([glyphs[0].bounds[0] - item.x, cy - (item.y + item.h / 2)]);
  }
  return Object.fromEntries(Object.entries(by).map(([r, v]) => [r, [Math.round(median(v.map((p) => p[0]))), Math.round(median(v.map((p) => p[1]))), v.length]]));
}
// 区域のずれのうち、当てる場所をずらす物（数が足り、位置の許し BOX_TOL より大きく動き、区域のずれの表の幅に入っている物）。無ければ null
const shiftOf = (ctx, scene, offsets, where) => {
  const region = regionOf(where);
  const o = offsets[region];
  return o && moved(o) && offsetFits(ctx.config, scene, region, o, ctx.offsetRows) === true ? o : null;
};
const shifted = (r, o) => ({ ...r, x: r.x + o[0], y: r.y + o[1] });

// 全部の場面を比べる。返す値: { counts, perScene: { 場面: 数 }, diffs: [{ scene, kind, subject, prop, electron, gpui, how, where }],
//   missing: [見つからなかった物 { scene, kind, subject, where }]（字・飾り・アイコン・箱。見つからない物の表で見る）,
//   offsets: { 場面: { 区域: [dx, dy, 数] } }（区域のずれ。regionOffsets） }
//   区域のずれが表（ctx.offsetRows。組は ctx.config）の幅に入っている区域では、字・アイコンは最初からずらした所で当て（見つからなければ
//   そのままの場所）、四隅の箱はそのままの場所で見つからなければずらした所で当てる。中の字で相手を決めた箱の位置は、Electron 版の位置から見る
export function compareScenes(E, G, ctx = {}) {
  ctx = { config: '*', offsetRows: [], ...ctx };
  const offsetsByScene = {};
  const diffs = [];
  // 見つからなかった物（違いにはしない。見つからない物の表 docs/parity-text-missing.tsv に照らす。missingProblems）
  const missing = [];
  const counts = { texts: 0, textSame: 0, textMissing: 0, textFar: 0, icons: 0, iconSame: 0, iconMissing: 0, boxes: 0, boxSame: 0, boxMissing: 0 };
  // 場面ごとの数（知らせるだけ）
  const perScene = {};
  for (const [scene, e] of Object.entries(E)) {
    const g = G[scene];
    const sc = (perScene[scene] = { texts: 0, textMissing: 0, icons: 0, iconMissing: 0, boxes: 0, boxMissing: 0 });
    if (!g) {
      // jade-gpui の側に場面が無い: どれも見つからない（見つからない物の表に無い物として落ちる）
      sc.texts = sc.textMissing = e.texts.length;
      sc.icons = sc.iconMissing = (e.icons ?? []).length;
      sc.boxes = sc.boxMissing = (e.boxes ?? []).length;
      for (const item of e.texts) missing.push({ scene, kind: item.kind === 'pseudo' ? '飾り' : '字', subject: subjectOf(item), where: item.where });
      for (const icon of e.icons ?? []) missing.push({ scene, kind: 'アイコン', subject: subjectOf(icon), where: icon.where });
      for (const box of e.boxes ?? []) missing.push({ scene, kind: '箱', subject: subjectOf(box), where: box.where });
      continue;
    }
    const glyphs = visibleGlyphs(g.glyphs, g.quads);
    // 先に、そのままの場所で字を当て、区域のずれを測る
    const first = e.texts.map((item) => matchText(item, glyphs));
    const offsets = (offsetsByScene[scene] = regionOffsets(e.texts.map((item, i) => ({ item, glyphs: first[i]?.glyphs })).filter((p) => p.glyphs)));
    for (const [i, item] of e.texts.entries()) {
      counts.texts++;
      sc.texts++;
      // 表の幅に入って動いた区域は、最初からずらした所で当てる（もとの場所の近くの別の同じ字に当たらないように）
      const o = shiftOf(ctx, scene, offsets, item.where);
      // ずらした区域で、ずらした所に無ければ、1 回目の当たりへ戻るのは近く（上下 DY の中。how: 'text'）の物だけ。遠い当たりは、別の所の
      //   同じ字（タブの名前と場所の行など）のことがあり、本当に消えた字を隠す（追いレビューの細かい 1）
      const m = o ? (matchText(shifted(item, o), glyphs) ?? (first[i]?.how === 'text' ? first[i] : null)) : first[i];
      const base = { scene, kind: item.kind === 'pseudo' ? '飾り' : '字', subject: subjectOf(item), where: item.where };
      if (!m) {
        counts.textMissing++;
        sc.textMissing++;
        missing.push({ ...base });
        continue;
      }
      if (m.how === 'far') counts.textFar++;
      const d = textDiffs(item, glyphStyle(m.glyphs), m.glyphs);
      if (!d.length) counts.textSame++;
      for (const x of d) diffs.push({ ...base, ...x, how: m.how });
    }
    for (const icon of e.icons ?? []) {
      // 透明度 0 の物（乗せたときだけ出す表のコピーの印など）は、見えていないので比べない（書き出し electron.cjs でも外す。
      //   比べると、jade-rs の側で近くに描いた別の物の色と比べ、出る回と出ない回があった。2026-12-02）
      if (icon.color[3] < 0.01) continue;
      counts.icons++;
      sc.icons++;
      const io = shiftOf(ctx, scene, offsets, icon.where);
      // ずらした区域のアイコンは、ずらした所だけで当てる（もとの場所の近くの別の物に戻らない。追いレビューの細かい 1）
      const c = io ? iconColor(shifted(icon, io), glyphs) : iconColor(icon, glyphs);
      if (!c) {
        counts.iconMissing++;
        sc.iconMissing++;
        missing.push({ scene, kind: 'アイコン', subject: subjectOf(icon), where: icon.where });
        continue;
      }
      const gc = parseHex(c);
      if (sameColor(icon.color, gc)) counts.iconSame++;
      else diffs.push({ scene, kind: 'アイコン', subject: subjectOf(icon), where: icon.where, prop: '色', electron: showColor(icon.color), gpui: showColor(gc) });
    }
    for (const box of e.boxes ?? []) {
      counts.boxes++;
      sc.boxes++;
      // 中に字のある箱は、中の字で相手（jade-rs の四角）を決め、位置は最後の手がかりにする（boxByText）。
      //   四隅の位置だけで組むと、行がずれたときに、別の札どうしを比べた（帳面の 15-notice。R190）
      const byText = boxByText(box, e.texts, glyphs, g.quads);
      let at = byText ? { ...box, x: byText.x, y: byText.y } : box;
      let same = matchBox(at, g.quads);
      // 四隅で見つからなければ、区域のずれの分ずらして当て直す。位置の違いは、ずらした場所から見る（区域全体の動きは違いにしない）
      // 中の字で相手を決めた箱の位置は、前のとおり Electron 版の位置から見る（ずらした場所から見ると、前からある位置の違いの値まで
      //   変わり、表の行が当たらなくなった）
      let expect = box;
      const bo = !byText && !same.length ? shiftOf(ctx, scene, offsets, box.where) : null;
      if (bo) {
        at = shifted(box, bo);
        same = matchBox(at, g.quads);
        expect = at;
      }
      if (!same.length) {
        counts.boxMissing++;
        sc.boxMissing++;
        missing.push({ scene, kind: '箱', subject: subjectOf(box), where: box.where });
        continue;
      }
      const d = boxDiffs(at, same, g.quads);
      // 字で組んだ相手が、四隅の位置の許しより離れていれば、「位置」の違いとして出す（色の違いと別に）
      const dx = Math.round(at.x - expect.x);
      const dy = Math.round(at.y - expect.y);
      if (Math.abs(at.x - expect.x) > BOX_TOL || Math.abs(at.y - expect.y) > BOX_TOL) d.push({ prop: '位置', electron: 'ずれ無し', gpui: `Δx ${dx}・Δy ${dy}` });
      if (!d.length) counts.boxSame++;
      for (const x of d) diffs.push({ scene, kind: '箱', subject: subjectOf(box), where: box.where, ...x });
    }
  }
  return { counts, perScene, diffs, missing, offsets: offsetsByScene };
}

// ---- 既知の違いの表（docs/parity-text.tsv） ----
//   列: 組（テーマ:形。* はどれでも）・場面（* はどれでも。終わりの * は前方一致）・種類・対象（終わりの * は前方一致）・項目・
//     Electron・jade-rs（違いの値。* は書けない）・状態（STATES のどれか）・担当（直す枝の名前。空でもよい）・理由
export const TABLE_COLUMNS = ['組', '場面', '種類', '対象', '項目', 'Electron', 'jade-rs', '状態', '担当', '理由'];
// 表の状態: 未判断（まだ決めていない）・直す（直すと決めた）・直した（直して、行を消す前）・劣っていない（違うが劣っていない。理由に訳）・
//   迷う（直すか決められない。理由に訳）・道具（字の突き合わせの道具が、別の物と取り違えて比べている。理由に、何と何を取り違えているか。
//   未判断と別の上限で数える。追いレビューの大事 2）
export const TABLE_STATES = ['未判断', '直す', '直した', '劣っていない', '迷う', '道具'];

export function parseTable(tsv) {
  const lines = tsv.split(/\r?\n/);
  const head = lines[0].split('\t');
  if (TABLE_COLUMNS.some((c, i) => head[i] !== c)) throw new Error(`表の見出しが ${TABLE_COLUMNS.join(' / ')} ではありません`);
  const rows = [];
  lines.slice(1).forEach((line, i) => {
    if (!line.trim()) return;
    const c = line.split('\t');
    if (c.length !== TABLE_COLUMNS.length) throw new Error(`表の ${i + 2} 行目: 列が ${c.length} 個です（${TABLE_COLUMNS.length} 個）`);
    if (!c[9].trim()) throw new Error(`表の ${i + 2} 行目: 理由がありません`);
    // 値に * を書くと、その項目が、この先どの値に変わっても落ちなくなる（レビュー）。組で違う値は、組ごとの行にする
    if (c[5] === '*' || c[6] === '*') throw new Error(`表の ${i + 2} 行目: 値に * は書けません（組で違う値は、組ごとの行にする）`);
    if (!TABLE_STATES.includes(c[7])) throw new Error(`表の ${i + 2} 行目: 状態「${c[7]}」は ${TABLE_STATES.join('・')} のどれかにします`);
    rows.push({ line: i + 2, config: c[0], scene: c[1], kind: c[2], subject: c[3], prop: c[4], electron: c[5], gpui: c[6], state: c[7], owner: c[8], reason: c[9] });
  });
  return rows;
}

const fits = (pattern, value) => pattern === '*' || pattern === value || (pattern.endsWith('*') && value.startsWith(pattern.slice(0, -1)));

// 位置の値（'Δx 11・Δy -10'。表の行は 'Δx 8〜14・Δy -13〜-7' の幅でもよい）を [[x の下, 上], [y の下, 上]] にする（形が違えば null）
const POSITION = /^Δx (-?[\d.]+)(?:〜(-?[\d.]+))?・Δy (-?[\d.]+)(?:〜(-?[\d.]+))?$/;
const parsePosition = (s) => {
  const m = POSITION.exec(s ?? '');
  return m ? [[+m[1], +(m[2] ?? m[1])], [+m[3], +(m[4] ?? m[3])]] : null;
};
// 位置の違いの値 got が、表の行の値 want（幅）の中か。上の物が 1px 動いただけで、位置の行がまとめて当たらなくならないように、
//   表は幅で持つ（字の突き合わせの合わせ方の追いレビューの重要 1）。幅を出た・向きが変わったら当たらない
const inPosition = (want, got) => {
  const w = parsePosition(want);
  const g = parsePosition(got);
  return !!w && !!g && g.every(([v], k) => v >= w[k][0] && v <= w[k][1]);
};
// 表の行の下書きに書く、位置の値の幅（今の値の ±POSITION_SLACK）
export const POSITION_SLACK = 3;
export function positionRange(value) {
  const p = parsePosition(value);
  if (!p) return value;
  const r = ([v]) => `${v - POSITION_SLACK}〜${v + POSITION_SLACK}`;
  return `Δx ${r(p[0])}・Δy ${r(p[1])}`;
}

// 違いが、表のどの行に当たるか（当たらなければ undefined）
export function knownRow(diff, config, rows) {
  const sameValue = (r) => r.electron === diff.electron && (r.gpui === diff.gpui || (diff.prop === '位置' && inPosition(r.gpui, diff.gpui)));
  return rows.find((r) => fits(r.config, config) && fits(r.scene, diff.scene) && r.kind === diff.kind && fits(r.subject, diff.subject) && r.prop === diff.prop && sameValue(r));
}

// 表の状態ごとの行の数（{ 未判断: 2, 直す: 1 }。行の無い状態は出さない）
export function stateCounts(rows) {
  const out = {};
  for (const r of rows) out[r.state] = (out[r.state] ?? 0) + 1;
  return out;
}

// 状態ごとの数が、上限（docs/parity-text-states.json。{ 状態: 上限 }）を超えていれば、その文の一覧。
//   未判断の行は当たれば通るので、上限が無いと、増えても結果に出なかった（字の突き合わせの合わせ方の追いレビューの細かい 2）
export function stateProblems(counts, limits) {
  return Object.entries(limits)
    .filter(([state, limit]) => (counts[state] ?? 0) > limit)
    .map(([state, limit]) => `表の状態「${state}」の行が ${counts[state]}（上限 ${limit}。判断して状態を変えるか、増やした訳を書いて上限を上げる）`);
}

// 色の項目（字の色・アイコンの色・箱の地と線）
const COLOR_PROPS = ['色', '地', '線'];
// '#rrggbb'・'#rrggbb@0.55'・'#rrggbb（下の地）' を [r, g, b, a] にする（色でなければ null）
const parseShown = (s) => {
  const m = /^(#[0-9a-f]{6})(?:@([\d.]+))?/i.exec(s ?? '');
  if (!m) return null;
  const c = parseHex(m[1]);
  return m[2] === undefined ? c : [c[0], c[1], c[2], +m[2]];
};

// 違いが、jade-rs でわざと違えた値（docs/theme-overrides.tsv。tools/theme-overrides.mjs）の色の違いか。
//   組のテーマで、すりガラスがオフの行（字の突き合わせはすりガラスをオフで回す）の Electron 版の値 → jade-rs の値と、
//   違いの両方の色が同じ（色の許しの中）なら、わざととする。上書きの値と違う色は、今までどおり落とす
export function overrideRow(diff, config, overrides) {
  if (!COLOR_PROPS.includes(diff.prop)) return undefined;
  const theme = config.split(':')[0];
  const e = parseShown(diff.electron);
  const g = parseShown(diff.gpui);
  if (!e || !g) return undefined;
  // 上書きした色を、両方で同じ不透明度で描いた違い（--sub を 70% で描いた字など）は、色だけで照らす。
  //   上書きは色を変えるだけなので、濃さ（不透明度）まで違うものは、別の違いとして落とす
  const same = Math.abs(e[3] - g[3]) <= 0.005;
  const rgbOf = (c) => [c[0], c[1], c[2], 1];
  const [ec, gc] = same ? [rgbOf(e), rgbOf(g)] : [e, g];
  return overrides.find((o) => o.theme === theme && o.glass === 'オフ' && sameColor(parseShown(o.electron) ?? [-9, -9, -9, -9], ec) && sameColor(parseShown(o.jadeRs) ?? [-9, -9, -9, -9], gc));
}

// 違いの一覧を、表と上書きの一覧に照らす。返す値: { unknown: どちらにも無い違い, used: 当たった表の行の番号の Set, overridden: 上書きで通した違いの数 }
export function applyTable(diffs, config, rows, overrides = []) {
  const unknown = [];
  const used = new Set();
  let overridden = 0;
  for (const d of diffs) {
    const r = knownRow(d, config, rows);
    if (r) used.add(r.line);
    else if (overrideRow(d, config, overrides)) overridden++;
    else unknown.push(d);
  }
  return { unknown, used, overridden };
}

// 表の 1 行の形にする（表に無い違いを、そのまま貼れる形で出す）
//   位置の違いは、今の値の ±POSITION_SLACK の幅にする
export const asRow = (d, config) => [config, d.scene, d.kind, d.subject, d.prop, d.electron, d.prop === '位置' ? positionRange(d.gpui) : d.gpui, '未判断', '', '（理由）'].join('\t');

// ---- 見つからない物の表（docs/parity-text-missing.tsv） ----
//   列: 組（テーマ:形。* は回した組のそれぞれ）・場面・種類（字・飾り・アイコン・箱）・対象（compareScenes の subject）・
//     数（その組・場面で、その対象が見つからない数。1 以上）・理由（空でもよい）。
//   見つからない字・アイコン・箱は違いにしない（文の違い・並べ方の違いのことが多い）。前は場面ごとの数の上限で見ていたが、上限に
//   余裕があり、数だけなので、差のある字が見つからなくなっても黙って通った（2026-12-02。拡大率が 125% のとき、設定の除外の欄の字が
//   見つからず、表に無い違いが消えた）。名前と数で並べ、表より増えても（新しく見つからない）、減っても（見つかるようになった）落とす。
//   場面を撮り損ねたときも、たくさんの物が新しく見つからなくなるので落ちる
export const MISSING_COLUMNS = ['組', '場面', '種類', '対象', '数', '理由'];
export const MISSING_KINDS = ['字', '飾り', 'アイコン', '箱'];

export function parseMissing(tsv) {
  const lines = tsv.split(/\r?\n/);
  if (MISSING_COLUMNS.some((c, i) => lines[0].split('\t')[i] !== c)) throw new Error(`見つからない物の表の見出しが ${MISSING_COLUMNS.join(' / ')} ではありません`);
  const rows = [];
  lines.slice(1).forEach((line, i) => {
    if (!line.trim()) return;
    const c = line.split('\t');
    const n = i + 2;
    if (c.length !== MISSING_COLUMNS.length) throw new Error(`見つからない物の表の ${n} 行目: 列が ${c.length} 個です（${MISSING_COLUMNS.length} 個）`);
    if (!MISSING_KINDS.includes(c[2])) throw new Error(`見つからない物の表の ${n} 行目: 種類「${c[2]}」は ${MISSING_KINDS.join('・')} のどれかにします`);
    const count = Number(c[4]);
    if (!Number.isInteger(count) || count < 1) throw new Error(`見つからない物の表の ${n} 行目: 数「${c[4]}」は 1 以上の整数にします`);
    rows.push({ line: n, config: c[0], scene: c[1], kind: c[2], subject: c[3], count, reason: c[5].trim() });
  });
  return rows;
}

// 見つからない物の対象の字のうち、日によって変わる物（ホームの画面の今日の日付・曜日）は、決まった名前にして数える。
//   表に日付の字をそのまま書くと、日が変わるたびに食い違った（2026-12-03）。表の下書きもこの名前で書く（run.mjs の missingDraft）
export const stableSubject = (s) =>
  String(s)
    .replace(/^\d{1,2}月\d{1,2}日$/, '（日付）')
    .replace(/^[月火水木金土日]曜日$/, '（曜日）');
const missingKey = (m) => [m.scene, m.kind, stableSubject(m.subject)].join('\t');

// 組 pair の見つからない物（compareScenes の missing）を、表に照らす。返す値: 問題の文の一覧
export function missingProblems(pair, missing, rows) {
  const now = new Map();
  for (const m of missing) now.set(missingKey(m), (now.get(missingKey(m)) ?? 0) + 1);
  const want = new Map();
  const lines = new Map();
  for (const r of rows.filter((r) => r.config === '*' || r.config === pair)) {
    const k = missingKey(r);
    want.set(k, (want.get(k) ?? 0) + r.count);
    lines.set(k, [...(lines.get(k) ?? []), r.line]);
  }
  const out = [];
  for (const k of new Set([...now.keys(), ...want.keys()])) {
    const [scene, kind, subject] = k.split('\t');
    const n = now.get(k) ?? 0;
    const m = want.get(k) ?? 0;
    const at = lines.has(k) ? `表の ${lines.get(k).join('・')} 行目` : '表に無い';
    if (n > m) out.push(`${pair} ${scene}: ${kind}「${subject}」が新しく見つからない（${n}。${at} は ${m}。差が隠れていないかを見る）`);
    else if (n < m) out.push(`${pair} ${scene}: ${kind}「${subject}」が ${m} のはずが ${n}（見つかるようになった。${at}を直す）`);
  }
  return out;
}

// 違いの表の行 row が当たらないのは、その字がいま見つからないからか（missingByPair: { 組: compareScenes の missing }）。
//   見つからなければ違いも出ないので、直ったとはしない（拡大率 1 では、ヘルプの表の長い列の字が見つからず、5 行が当たらなかった）
export function hiddenByMissing(row, missingByPair) {
  return Object.entries(missingByPair).some(
    ([pair, missing]) => fits(row.config, pair) && missing.some((m) => fits(row.scene, m.scene) && m.kind === row.kind && fits(row.subject, m.subject)),
  );
}
