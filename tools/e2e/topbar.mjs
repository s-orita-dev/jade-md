// 一番上の段（アプリバーを無くした形。2026-12-02 のユーザーの決め）の「持ち場」の約束を、描いた物（要素の枠）から確かめる道具。
//   一番上の段は 1 本で、持ち場は 3 つ: 左の持ち場（サイドバーのトグル）・ペインの持ち場（ペインごとのタブの段）・
//   窓の持ち場（目次・最小化・最大化・閉じる）。部品は自分の持ち場の外に描かず、押せない（cases/topbar.test.mjs が回す）。
//   試作の窓で、右のペインの鍵・分割が窓の最小化の下に入り、押すと取り違える、をユーザーが見つけたのが始まり。
//
//   見ること:
//     ・アプリバー（#titlebar）が無い。窓の持ち場は窓の右上の角（上の端・右の端）にあり、タブの段は一番上の段にある
//     ・窓の持ち場に接するペインの道具（鍵・分割・「…」）は、窓の持ち場のすぐ左に、目次と窓のボタンと同じ間（ZONE_GAP）で並ぶ
//       （2026-12-02 のユーザーの決め「右に寄せて整列」）。掴み代（GRIP）は、その道具の組のすぐ左に取る
//     ・窓の持ち場に、タブ・＋の見えている四角が入らない。道具の組の左の掴み代は、タブの並びを選んだタブ 1 枚まで縮めてから
//       16px まで縮む
//     ・「…」にたたむのは、選んだタブ 1 枚・＋・16px の空き・鍵・分割が入らないときだけ
//     ・サイドバーの歯車は、サイドバーの一番上の段の右の端。並び順・新規メモ・新規フォルダは、検索の欄と同じ行の、欄の右
//     ・左の持ち場（トグル）に、ペインの部品・サイドバーの頭のボタンの四角が入らない
//     ・一番上の段のボタン（＋・鍵・分割・「…」・鍵の印）どうし、ボタンとタブが重ならない
//     ・閲覧専用の間は、どの幅でも鍵の印（ボタンか、たたんだときの印）が見えている
//     ・字を打つ欄（パレット・サイドバーの検索）と、上に出る物（メニュー・設定・確認の画面）が、切れずに見えていて、
//       字を打つ欄は持ち場に重ならない

/** 窓の持ち場の左の掴み代（app/titlebar.rs の GRIP と同じ） */
export const GRIP = 56;
/** 一番上の段の高さ（app/titlebar.rs の TOP_H と同じ） */
export const TOP_H = 36;
/** 窓の持ち場の、目次と窓のボタンの間（app/titlebar.rs の ZONE_GAP と同じ）。窓の持ち場に接する道具の組も、この間で並ぶ */
export const ZONE_GAP = 4;
/** ペインの道具どうしの間（app/panes.rs の TOOLS_GAP）と、タブの並びと道具の間の空きの下限（SPACER_MIN） */
// タブの幅の下限（panes.rs の TAB_MIN_W）
const TAB_MIN_W = 96;
const TOOLS_GAP = 4;
const SPACER_MIN = 16;
/** ブロック・帳面の帯のボタンの外の余白（＋・分割を閉じる・「…」は左右 4px、閲覧専用は 2px。app/panes.rs の topbar_button_el） */
const BTN_MARGIN = 4;
const LOCK_MARGIN = 2;

const box = (b) => (b ? { x: b[0], y: b[1], w: b[2], h: b[3] } : null);
// 重なりの面積。1px 以下の重なりは数えない（125% などの拡大率で、四角の端が 1px 未満ずれて重なるため）
const overlap = (a, b) => {
  const w = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
  const h = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
  return w > 1 && h > 1 ? w * h : 0;
};
const span = (a) => `[${[a.x, a.y, a.w, a.h].map((v) => Math.round(v)).join(', ')}]`;
const union = (bs) => {
  const x = Math.min(...bs.map((b) => b.x));
  const y = Math.min(...bs.map((b) => b.y));
  return { x, y, w: Math.max(...bs.map((b) => b.x + b.w)) - x, h: Math.max(...bs.map((b) => b.y + b.h)) - y };
};
// ペインの段の部品（タブ・タブの閉じる・＋・鍵・分割・「…」・鍵の印）
const PANE_PART = /^(tab-[lr]-\d+|tab-close-[lr]-\d+|tab-new-\d|tab-lock-\d|tab-close-pane-\d|tab-more-\d|tab-lock-mark-\d)$/;
const BUTTON = /^(tab-new-\d|tab-lock-\d|tab-close-pane-\d|tab-more-\d|tab-lock-mark-\d)$/;
const SIDE_HEAD = /^(sort-key|new-memo|new-folder|rail-settings)$/;
// ペインの道具（＋のほか）。番号はペイン（1 = 左・分割していないときの 1 つ、0 = 右）
const TOOL = /^(tab-lock|tab-close-pane|tab-more|tab-lock-mark)-(\d)$/;
const INPUTS = ['quick-input', 'search-field'];
const OVERLAYS = ['ctxmenu', 'set-dialog', 'ask'];

// 一番上の段で押せる物（この上は、つかんで動かす所にしない）。タブの並び（帯）・タブ・ペインの道具・トグル・サイドバーの頭のボタン・
//   目次・共有の終了
const PRESSABLE = /^(tab-strip-[lr]|tab-[lr]-\d+|tab-close-[lr]-\d+|tab-new-\d|tab-lock-\d|tab-close-pane-\d|tab-more-\d|tab-lock-mark-\d|tb-info|share-stop|rail-sidebar|rail-settings|sort-key|new-memo|new-folder)$/;
// 仕切り（サイドバーとペインの間・ペインどうしの間）は窓の上まで伸び、一番上の段では、つかむ所でもそうでなくてもよい
//   （仕切りは隠さないので、下に敷いたつかむ帯が透ける。仕切りを動かすのは段の下でできる）
const EITHER = /^(side-splitter|pane-divider)$/;
const WIN_KIND = { 'win-min': 'min', 'win-max': 'max', 'win-close': 'close' };
const inside = (r, x, y) => x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;

/**
 * 一番上の段の「つかんで動かす所」の約束の破れを、文の配列で返す（破れが無ければ空）。段を数 px 刻みでなめて、点ごとに
 *   GPUI が OS に答える種類（app.area('pointer', 'controls')。WM_NCHITTEST と同じ決め方）を読む:
 *   ・窓のボタン（最小化・最大化・閉じる）の上は、その種類
 *   ・押せる物（PRESSABLE）の上は、つかむ所でない
 *   ・ほかは全部つかむ所（上の端 0〜3px・帯の左右の余白・ペインの並びの上の余白・窓のボタンの間も。最大化の間は、OS の
 *     上の縁の帯が効かないので、上の端をつかんで下ろせるのはここだけ）
 * @param app lib.mjs の App
 * @param label 振り方の名前（文の頭に付ける）
 */
export async function topRowControlProblems(app, label = '') {
  const els = await app.elements('');
  const main = els.find((e) => e.id === 'main');
  const viewW = main ? main.bounds[0] + main.bounds[2] : 0;
  const vis = els.filter((e) => e.visible).map((e) => ({ id: e.id, r: box(e.visible) }));
  const wins = vis.filter((e) => WIN_KIND[e.id]);
  const press = vis.filter((e) => PRESSABLE.test(e.id));
  const either = vis.filter((e) => EITHER.test(e.id));
  const points = [];
  for (let y = 0.5; y < TOP_H; y += 3) for (let x = 0.5; x < viewW; x += 4) points.push([x, y]);
  const got = await app.area('pointer', 'controls', { points });
  const bad = new Map();
  points.forEach(([x, y], i) => {
    if (either.some((e) => inside(e.r, x, y))) return;
    const win = wins.find((e) => inside(e.r, x, y));
    const want = win ? WIN_KIND[win.id] : press.some((e) => inside(e.r, x, y)) ? null : 'drag';
    if (got[i] === want) return;
    // 押せる物・窓のボタンの縁（1px 以内）は、丸めで隣と食い違うので数えない
    const near = [...wins, ...press].some((e) => inside({ x: e.r.x - 1, y: e.r.y - 1, w: e.r.w + 2, h: e.r.h + 2 }, x, y) && !inside({ x: e.r.x + 1, y: e.r.y + 1, w: e.r.w - 2, h: e.r.h - 2 }, x, y));
    if (near) return;
    const key = `${want}→${got[i]}`;
    const b = bad.get(key) ?? { n: 0, xs: [x, x], ys: [y, y] };
    b.n++;
    b.xs = [Math.min(b.xs[0], x), Math.max(b.xs[1], x)];
    b.ys = [Math.min(b.ys[0], y), Math.max(b.ys[1], y)];
    bad.set(key, b);
  });
  return [...bad].map(([k, b]) => `${label}: ${k} が ${b.n} 点（x ${Math.round(b.xs[0])}〜${Math.round(b.xs[1])}・y ${Math.round(b.ys[0])}〜${Math.round(b.ys[1])}）`);
}

/**
 * 持ち場の約束の破れを、文の配列で返す（破れが無ければ空）
 * @param app lib.mjs の App
 * @param label 振り方の名前（文の頭に付ける）
 */
export async function topRowProblems(app, label = '') {
  const s = await app.state();
  const els = await app.elements('');
  const vis = new Map(els.filter((e) => e.visible).map((e) => [e.id, box(e.visible)]));
  const full = new Map(els.map((e) => [e.id, box(e.bounds)]));
  const out = [];
  const say = (m) => out.push(`${label}: ${m}`);
  // 窓の幅は、描いた本文の場所（#main）の右の端で見る（状態の viewport は、大きさを変えた直後に 1 つ前の値のことがある）
  const main = full.get('main');
  const viewW = main ? main.x + main.w : undefined;
  if (full.get('titlebar')) say('アプリバー（#titlebar）がある');
  // 窓の持ち場は、目次と窓のボタンを合わせた四角
  const zoneParts = ['tb-info', 'win-min', 'win-max', 'win-close'].map((id) => vis.get(id)).filter(Boolean);
  if (zoneParts.length < 4) {
    say('窓の持ち場（目次・最小化・最大化・閉じる）が見えない');
    return out;
  }
  const zone = union(zoneParts);
  if (zone.y > 0.5) say(`窓の持ち場が窓の上の端に無い ${span(zone)}`);
  if (viewW && Math.abs(zone.x + zone.w - viewW) > 1) say(`窓の持ち場が窓の右の端に無い ${span(zone)}（窓の幅 ${viewW}）`);
  if (zone.h > TOP_H + 1) say(`窓の持ち場が一番上の段より高い ${span(zone)}`);
  // タブの並びは一番上の段から始まる（窓枠は、並びの真ん中を一番上の段の下の端の枠の線に置くので、下の半分は段の下に出る。
  //   2026-12-02 のユーザーの決め「検索窓の上部線と高さを一致」）
  for (const [id, r] of vis) {
    if (/^tab-strip-[lr]$/.test(id) && r.y >= TOP_H) say(`タブの段 ${id} ${span(r)} が一番上の段から始まらない`);
  }
  // 窓の持ち場に接するペイン（情報パネルを閉じているとき。分割なら右、でなければ 1 つ）と、その道具の組
  const split = Array.isArray(s.other_tabs);
  const edgePane = s.sidebar?.panel ? null : split ? '0' : '1';
  const tools = (pane) =>
    [...vis]
      .filter(([id, r]) => TOOL.exec(id)?.[2] === pane && r.w > 4 && r.y < TOP_H)
      .map(([id, r]) => ({ id, r }))
      .sort((a, b) => a.r.x - b.r.x);
  const edgeTools = edgePane ? tools(edgePane) : [];
  if (edgeTools.length) {
    const last = edgeTools[edgeTools.length - 1].r;
    const gap = zone.x - (last.x + last.w);
    if (Math.abs(gap - ZONE_GAP) > 1.5) say(`窓の持ち場に接するペインの道具が、窓の持ち場の ${ZONE_GAP}px 左に並んでいない（間 ${Math.round(gap)}px。${edgeTools.map((t) => t.id).join('・')}）`);
    // 道具どうしは詰める（ブロック・帳面は、ボタンの外の余白 2〜4px が両側に付く。style.css 323・327 行）
    for (let i = 1; i < edgeTools.length; i++) {
      const g = edgeTools[i].r.x - (edgeTools[i - 1].r.x + edgeTools[i - 1].r.w);
      if (g > TOOLS_GAP + BTN_MARGIN * 2 + 1.5) say(`${edgeTools[i - 1].id} と ${edgeTools[i].id} の間が ${Math.round(g)}px 空いている`);
    }
  }
  // 掴み代は、窓の持ち場に接する道具の組（無ければ窓の持ち場）のすぐ左（タブの並び・＋と道具の間）。足りないときは 3 段で縮む
  //   （2026-12-02 の親の頼み）: ① タブの並びが選んだタブ 1 枚まで縮む（掴み代は 56px のまま）→ ② 掴み代が 16px（SPACER_MIN）まで
  //   縮む → ③「…」にたたむ。たたんだ後も同じ順で、それでも道具が入らない狭さでだけ、16px より縮む（道具を切らない）。
  //   ここで見るのは、① の前に掴み代が縮んでいないこと（並びに、どのタブより広い幅が見えているのに 56px を切っている）と、
  //   並びが見えている間は 16px を切らないこと
  const anchor = edgeTools.length ? edgeTools[0].r.x : zone.x;
  const edgeIds = new Set(edgeTools.map((t) => t.id));
  if (edgePane && edgeTools.length) {
    const side = edgePane === '1' ? 'l' : 'r';
    const strip = vis.get(`tab-strip-${side}`);
    const plus = vis.get(`tab-new-${edgePane}`);
    const ends = [strip, plus].filter((b) => b && b.w > 1).map((b) => b.x + b.w);
    const tabW = Math.max(0, ...[...full].filter(([id]) => new RegExp(`^tab-${side}-\\d+$`).test(id)).map(([, b]) => b.w));
    if (ends.length && strip && strip.w > 1) {
      const gap = anchor - Math.max(...ends);
      if (gap < SPACER_MIN - 1.5) say(`窓の持ち場に接するペインの掴み代が ${Math.round(gap)}px（${SPACER_MIN}px より狭い。タブの並びが見えている）`);
      else if (gap < GRIP - 1.5 && strip.w > tabW + 2) say(`掴み代が ${Math.round(gap)}px に縮んでいるのに、タブの並びが ${Math.round(strip.w)}px 見えている（選んだタブ 1 枚 ≦ ${Math.round(tabW)}px まで並びを先に縮める）`);
    }
  }
  const keepOut = [{ name: '窓の持ち場', r: zone }];
  const toggle = vis.get('rail-sidebar');
  if (!toggle) say('左の持ち場のトグル（#rail-sidebar）が見えない');
  else {
    if (toggle.y + toggle.h > TOP_H + 1 || toggle.x > 40) say(`トグルが左上に無い ${span(toggle)}`);
    keepOut.push({ name: '左の持ち場', r: toggle });
  }
  for (const [id, r] of vis) {
    if (!PANE_PART.test(id) && !SIDE_HEAD.test(id)) continue;
    if (r.y > TOP_H || edgeIds.has(id)) continue;
    for (const k of keepOut) {
      if (overlap(r, k.r) > 0.5) say(`${id} ${span(r)} が${k.name} ${span(k.r)} に入っている`);
    }
  }
  // ボタンどうし・ボタンとタブ
  const buttons = [...vis].filter(([id]) => BUTTON.test(id));
  const tabs = [...vis].filter(([id]) => /^tab-[lr]-\d+$/.test(id));
  for (let i = 0; i < buttons.length; i++) {
    for (let j = i + 1; j < buttons.length; j++) {
      if (overlap(buttons[i][1], buttons[j][1]) > 0.5) say(`${buttons[i][0]} と ${buttons[j][0]} が重なる`);
    }
    for (const [tid, t] of tabs) {
      if (overlap(buttons[i][1], t) > 0.5) say(`${buttons[i][0]} とタブ ${tid} が重なる`);
    }
  }
  // 「…」にたたむのが早すぎないか: タブの並びの左の端から道具の右の端までに、タブ（全部見えていれば全部、でなければどのタブより広い
  //   幅＝選んだタブ 1 枚より広い）・＋・空き 16px（掴み代も 16px まで縮める）・鍵・分割（分割しているとき）を並べる幅があるのに、
  //   たたんでいれば破れ（2026-12-02 のユーザーの決め「もうちょっとギリギリまで」と親の頼み「3 段で縮む」）。ボタンの幅は「…」の幅で
  //   見積もる。窓枠（ボタンの高さ 22px）のボタンは外の余白を持たず、ほかの形はボタンの外の余白を足す
  for (const pane of ['0', '1']) {
    const more = vis.get(`tab-more-${pane}`);
    if (!more || more.w <= 4 || more.y > TOP_H) continue;
    const side = pane === '1' ? 'l' : 'r';
    const paneTabs = [...full].filter(([id]) => new RegExp(`^tab-${side}-\\d+$`).test(id));
    const strip = full.get(`tab-strip-${side}`);
    if (!paneTabs.length || !strip) continue;
    const allShown = paneTabs.every(([id, b]) => (vis.get(id)?.w ?? 0) >= b.w - 1);
    const limit = pane === edgePane ? zone.x - ZONE_GAP : more.x + more.w;
    const btn = more.w;
    const frame = more.h < 23;
    const pads = frame ? 0 : BTN_MARGIN * 2 + LOCK_MARGIN * 2 + (split ? BTN_MARGIN * 2 : 0);
    // 見えていないタブがあれば、「⋯」はタブの一覧を出すので、出ていてよい（2026-12-21 から）。ただし、下限の幅のタブ 1 枚・「⋯」・空き・
    //   ＋・鍵・分割を並べる幅があるなら、一番よく使う＋はたたまない（たたむのは使う頻度の低い順。panes.rs の fold_count）
    if (!allShown) {
      const needPlus = TAB_MIN_W + btn + SPACER_MIN + btn + btn + (split ? TOOLS_GAP + btn : 0) + pads;
      if (limit - strip.x >= needPlus + 2 && !vis.get(`tab-new-${pane}`)) say(`tab-more-${pane}: タブ・＋・鍵・分割を並べる幅（${Math.round(limit - strip.x)}px ≧ ${Math.round(needPlus)}px）があるのに＋をたたんでいる`);
      continue;
    }
    const keep = Math.max(...paneTabs.map(([, b]) => b.x + b.w)) - strip.x;
    const need = keep + btn + SPACER_MIN + btn + (split ? TOOLS_GAP + btn : 0) + pads;
    if (limit - strip.x >= need + 2) say(`tab-more-${pane}: タブ・＋・鍵・分割を並べる幅（${Math.round(limit - strip.x)}px ≧ ${Math.round(need)}px）があるのに「…」にたたんでいる`);
  }
  // サイドバー: 歯車は一番上の段の右の端（検索の行の右の端の新規フォルダと右の端をそろえる）、並び順・新規メモ・新規フォルダは
  //   検索の欄の右（2026-12-02 のユーザーの決め）。帳面の #sidebar は朱の二重罫の分だけ広いので、サイドバーの端では比べない
  if (s.sidebar?.drawn) {
    const gear = vis.get('rail-settings');
    const folder = vis.get('new-folder');
    if (!gear) say('サイドバーの歯車（#rail-settings）が見えない');
    else {
      if (gear.y + gear.h > TOP_H + 1) say(`歯車がサイドバーの一番上の段に無い ${span(gear)}`);
      if (folder && Math.abs(folder.x + folder.w - (gear.x + gear.w)) > 2) say(`歯車 ${span(gear)} の右の端が、検索の行の右の端（新規フォルダ ${span(folder)}）とそろっていない`);
    }
    const field = full.get('search-field');
    for (const id of ['sort-key', 'new-memo', 'new-folder']) {
      const b = vis.get(id);
      if (!b || !field) continue;
      const cy = b.y + b.h / 2;
      if (cy < field.y || cy > field.y + field.h || b.x < field.x + field.w - 1) say(`${id} ${span(b)} が検索の欄 ${span(field)} の右に無い`);
    }
  }
  // 閲覧専用の鍵の印
  if (s.doc?.locked && !['tab-lock-0', 'tab-lock-1', 'tab-lock-mark-0', 'tab-lock-mark-1'].some((id) => vis.get(id)?.w > 4)) {
    say('閲覧専用なのに、鍵の印が見えない');
  }
  // 字を打つ欄と、上に出る物
  for (const id of [...INPUTS, ...OVERLAYS]) {
    const b = full.get(id);
    if (!b) continue;
    const v = vis.get(id);
    if (!v || v.w < b.w - 1 || v.h < b.h - 1) say(`${id} が切れている（${span(b)} のうち ${v ? span(v) : '見えない'}）`);
    if (INPUTS.includes(id)) {
      for (const k of keepOut) {
        if (overlap(b, k.r) > 0.5) say(`字を打つ欄 ${id} ${span(b)} が${k.name}に重なる`);
      }
    }
  }
  return out;
}
