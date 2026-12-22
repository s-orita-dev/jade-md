// 動く画面と Rust 版で、突き合わせる部品の対応表と、測り方（rust-record.mjs と look-check.mjs が使う）。
//   部品ごとに、枠（位置と大きさ。論理ピクセル）と、枠の中でいちばん多い色（地の色）を測る。
//   rust: Rust 版の部品の id（E2E の elements の id）。正規表現なら、合う id の見えている部品を上から並べた nth 番目（既定 0）
//   demo: 動く画面の部品（CSS セレクター。見えている最初の物）。box: 'content' なら、内側の箱（padding と枠の線を除く）を測る
//     （Rust 版の部品が、字を置く所だけを持つ物。タイトル欄は Rust 版では左右の余白 6px の内側が部品）
//   color: false の部品は、位置と大きさだけを見る（地の色が、ホバー・点滅するカーソル・線をまたぐ置き方などで揺れる物）
//   known: 合わせきれない差（理由のはっきりした物）。{ rect: [x, y, w, h] の差（動く画面 − Rust 版）, why }。この差を、ふつうの部品と
//     同じ許す差（TOL_PX）で求める。差が変われば（良くなっても）落ちるので、そのときは記録し直す（tools/cm-parity の known-quick.json と同じ考え方）

// 許す差: 位置と大きさは 3 論理ピクセルまで、色は 1 つの色の成分ごとに 2 まで（どちらも、合わせる前に決めた値。直しで広げない）
export const TOL_PX = 3;
export const TOL_RGB = 2;

export const PARTS = {
  // サイドバー（頭の行・検索の欄と、その下の 1 本の列）
  sidebar: { rust: 'sidebar', demo: '#sidebar' },
  'side-toggle': { rust: 'rail-sidebar', demo: '#btn-sidebar', color: false },
  gear: { rust: 'rail-settings', demo: '#btn-settings', color: false },
  // ふだんは検索の窓を開く行、絞り込んでいる間だけ欄
  'search-open': { rust: 'search-open', demo: '#demo-open-search', color: false },
  search: { rust: 'search-field', demo: '#search', color: false },
  sort: { rust: 'sort-key', demo: '#btn-sort', color: false },
  'new-memo': { rust: 'new-memo', demo: '#btn-new-memo', color: false },
  'new-folder': { rust: 'new-folder', demo: '#btn-new-folder', color: false },
  list: { rust: 'list-box', demo: '#demo-side' },
  // ルートの見出し「フォルダ」と、その下の最初のフォルダ（Rust 版の id は、どちらも dir-）
  'folder-head': { rust: /^dir-\d+$/, demo: '#demo-folders' },
  'list-row': { rust: /^dir-\d+$/, nth: 1, demo: '#list li' },
  'sel-row': { rust: /^tree-memo-\d+$/, nth: 4, demo: '#list li.sel' },
  'status-head': { rust: 'status-head', demo: '#statuspane-head' },
  'tag-head': { rust: 'tag-head', demo: '#tagpane-head' },
  'tag-row': { rust: /^tag-\d+$/, demo: '#tagpane-body .tag-row' },
  // 絞り込み中のタグ（infra。上から 5 つ目）の、選択の地
  'tag-active': { rust: /^tag-\d+$/, nth: 4, demo: '#tagpane-body .tag-row.active' },
  'tag-more': { rust: 'tag-more', demo: '#tagpane-body .demo-more-tags' },
  // 本文の側（タブの段・場所の行・タイトル・札・右下の表示）
  main: { rust: 'main', demo: '#main' },
  tab: { rust: 'tab-l-0', demo: '.pane.active .tab' },
  'new-tab': { rust: 'tab-new-1', demo: '.pane.active .btn-new-tab', color: false },
  lock: { rust: 'tab-lock-1', demo: '.pane.active .btn-lock', color: false },
  'path-row': { rust: 'path-row', demo: '.pane.active .demo-path' },
  title: { rust: 'title-field', demo: '.pane.active .e-title', box: 'content', color: false },
  'body-line': { rust: 'ln-0', demo: '.pane.active .cm-line' },
  'status-chip': { rust: 'status-chip', demo: '.pane.active .e-stchip' },
  'tag-add': { rust: 'tag-add', demo: '.pane.active .e-tag-add' },
  // 右下の表示は、枠の下の線をまたいで置く（上半分が本文の地、下半分がバーの色）ので、いちばん多い色が決まらない。位置だけを見る
  'doc-status': { rust: 'e-status', demo: '.pane.active .e-status', color: false },
  'code-copy': { rust: /^code-copy-\d+$/, demo: '.pane.active .cm-copy' },
  // 本文の中の部品（2026-12-08、表の幅が Rust 版 598px・動く画面 541px と違うのを、親の撮り比べで見つけた。この道具は本文の
  //   1 行目しか見ていなかった）。コールアウトとコードブロックの名前は、箱の線をまたいで置くので、位置だけを見る。表は見出しの行の
  //   セルを列ごとに見る（Rust 版の id は列の番号だけなので、上から 1 つ目が見出しの行）
  'callout-label': { rust: 'callout-label', demo: '.pane.active .cm-callout-label', color: false },
  'code-lang': { rust: 'code-lang', demo: '.pane.active .cm-code-lang', color: false },
  'table-col-0': { rust: 'jade-table-cell-0', demo: '.pane.active .cm-table-view th[data-row="0"][data-col="0"]' },
  'table-col-1': { rust: 'jade-table-cell-1', demo: '.pane.active .cm-table-view th[data-row="0"][data-col="1"]' },
  'table-col-2': { rust: 'jade-table-cell-2', demo: '.pane.active .cm-table-view th[data-row="0"][data-col="2"]' },
  'table-col-3': { rust: 'jade-table-cell-3', demo: '.pane.active .cm-table-view th[data-row="0"][data-col="3"]' },
  // 窓の持ち場（目次・最小化・最大化・閉じる）
  'info-btn': { rust: 'tb-info', demo: '#btn-info', color: false },
  'win-min': { rust: 'win-min', demo: '#win-min', color: false },
  'win-max': { rust: 'win-max', demo: '#win-max', color: false },
  'win-close': { rust: 'win-close', demo: '#win-close', color: false },
  // 情報パネル
  panel: { rust: 'side-panel', demo: '#infopanel' },
  // 節の見出しは、Rust 版では矢印と名前だけの部品で、Electron 版の行（枠の上の線を描く）と粒度が違うので、節の中の項目で比べる
  'panel-item': { rust: 'outline-0', demo: '#infopanel .ip-h' },
  'panel-backlink': { rust: 'backlink-0', demo: '#infopanel .ip-bl' },
  // 探す窓（Ctrl+P）
  'find-input': { rust: 'quick-input', demo: '#cmd-input' },
  'find-list': { rust: 'quick-list', demo: '#cmd-list' },
  'find-row': { rust: 'quick-0', demo: '#cmd-list li:not(.demo-sec)', color: false },
  // 図のあるメモ（2 つ目のタブ・図）
  tab2: { rust: 'tab-l-1', demo: '.pane.active .tab:nth-child(2)' },
  // 図の枠は、Rust 版では画像を囲む 1px の枠（rich_view.rs の rich_block_frame）。動く画面では、同じ枠を svg に付ける（look.css の「図の枠」）。
  //   図の大きさは、Rust 版が箱の大きさを見えない WebView2 で測り、resvg で描くため、同じ mermaid（11.17.2）・同じ指定でも 4% 大きい（2026-12-22）
  //   （並び・字の大きさは同じ。.audit/demo-rust-look.md の「図」）
  diagram: {
    rust: /^rich-block-\d+$/,
    demo: '.pane.active .cm-mermaid > svg',
    known: { rect: [-6.8, 3.2, 10, 0], why: "図: 本文の幅で止まる大きさの図は、Rust 版が枠の線と余白の分だけ内側に収める（同じ mermaid）" },
  },
  // タグで絞った一覧の、最初のメモ
  'hit-row': { rust: /^memo-\d+$/, demo: '#list li.memo' },
  // 設定の画面
  'set-page': { rust: 'set-page-0', demo: '#settings-nav button' },
  'set-appearance': { rust: 'appearance', demo: '#demo-appearance' },
  'set-close': { rust: 'set-close', demo: '#settings-close' },
  // 変数付きコピーの窓
  'vars-dialog': { rust: 'vars-dialog', demo: '#vars-dialog' },
  'vars-cancel': { rust: 'vars-cancel', demo: '#vars-cancel' },
  'vars-raw': { rust: 'vars-raw', demo: '#vars-raw' },
  'vars-ok': { rust: 'vars-ok', demo: '#vars-ok' },
  'vars-preview': { rust: 'vars-preview', demo: '#vars-preview' },
};

// 場面ごとに見る部品。浮く物（パレット・設定・変数の窓）に覆われる部品は、地の色が変わるので、覆う物と枠の大きい物だけにする
const SIDE = ['sidebar', 'side-toggle', 'gear', 'search-open', 'sort', 'new-memo', 'new-folder', 'list', 'folder-head', 'list-row', 'status-head', 'tag-head'];
const TOP = ['main', 'tab', 'new-tab', 'lock', 'info-btn', 'win-min', 'win-max', 'win-close'];
const BODY = ['callout-label', 'code-lang', 'table-col-0', 'table-col-1', 'table-col-2', 'table-col-3'];
const MEMO = ['path-row', 'title', 'status-chip', 'tag-add', 'body-line', 'doc-status', 'code-copy', ...BODY];
export const SCENE_PARTS = {
  start: [...SIDE, 'sel-row', ...TOP, ...MEMO],
  cursor: [...SIDE, 'sel-row', ...TOP, ...MEMO],
  // 情報パネルを開くと本文の欄が狭くなるので、表の列の幅の縮め方（table.rs の fit_columns）も見る
  panel: [...SIDE, 'sel-row', ...TOP, 'path-row', 'title', 'status-chip', 'tag-add', 'doc-status', ...BODY, 'panel', 'panel-item', 'panel-backlink'],
  find: ['find-input', 'find-list', 'find-row'],
  diagram: [...SIDE, ...TOP, 'tab2', 'path-row', 'title', 'doc-status', 'diagram'],
  tag: [...SIDE.filter((p) => p !== 'list-row' && p !== 'search-open'), 'search', 'tag-row', 'tag-active', 'tag-more', ...TOP, ...MEMO, 'hit-row'],
  settings: ['set-page', 'set-appearance', 'set-close'],
  vars: ['vars-dialog', 'vars-cancel', 'vars-raw', 'vars-ok', 'vars-preview'],
};

// 境目の帯（上の段とサイドバーの「ボーダーレス」）。Rust 版は、上の段・サイドバー・本文の欄の間に、線も、別の色の帯も無い
//   （2026-12-08、ユーザー「最低限、トップとサイドバーのボーダーレスはやってくれないと」）。帯の中の画素が 1 色（帯でいちばん多い色
//   から成分ごとに ±TOL_RGB）であることを見る。線が 1 本でも入れば落ちる。帯は論理ピクセルの [x, y, w, h]。
//   サイドバーと本文の欄は地の色が違うので、帯は x = 280 をまたがない。サイドバーの中に線は無い。
//   浮く物（探す窓・設定・変数の窓）の場面は、影と暗幕が掛かるので見ない
export const SEAMS = {
  'seam-top-side': [40, 1, 200, 38], // 上の段の、サイドバーの上（トグルと歯車の間）
  'seam-top-pane': [700, 1, 200, 36], // 上の段の、ペインの上（タブと鍵の間）
  'seam-side-top': [4, 36, 272, 4], // 上の段とサイドバーの中身の間
  'seam-side-edge': [275, 82, 4, 714], // サイドバーの右の端
  'seam-gutter': [283, 56, 6, 720], // 紙の左の端の内側
};
export const SEAM_SCENES = ['start', 'cursor', 'panel', 'diagram', 'tag'];

// 倍率を替えても回す場面。ホームページを見る人の倍率（100% が多い）でも、Rust 版の絵（125% で撮る。site/shots-src/README.md）と
//   同じ所に部品が来るかを見る。一覧の行の高さを見る人の倍率で丸めていたため、100% では選んだ行が 4px、notes の行が 5px 上に
//   ずれていたのを、125% だけで回す突き合わせは止められなかった（2026-12-08、ホームページの図 1 で絵と動く画面を替えたときに見えた）
export const OTHER_DPR = { dpr: 1, scenes: ['start'] };

// 動く画面のフォーカスの場所を、Rust 版の E2E の名前（apps/jade-gpui/src/app/e2e/areas/core.rs の focus。search・quick・editor・
//   other）にして返す式。本文にあるときは、カーソルの位置 [x, 上, 高さ]（論理ピクセル）も返す。カーソルは CodeMirror が描いた
//   縦線（.cm-cursor）。描いていなければ（窓が前に無いとき）、選択の位置。
//   変数付きコピーの窓の中は editor と呼ぶ（Rust 版の窓は編集欄の一部（apps/jade-gpui/src/editor/vars_dialog.rs）で、E2E は editor
//   と言う）。そのときのカーソルは比べない（inDialog。Rust 版の記録のカーソルは、窓の裏の本文の物）
export const focusExpression = `(() => {
  const a = document.activeElement;
  if (a?.closest?.('#vars-dialog')) return { name: 'editor', caret: null, inDialog: true };
  const name = a?.id === 'search' ? 'search' : a?.id === 'cmd-input' ? 'quick' : a?.closest?.('.pane.active .cm-content') ? 'editor' : 'other';
  if (name !== 'editor') return { name, caret: null };
  const layer = document.querySelector('.pane.active .cm-cursorLayer');
  // カーソルの点滅: CodeMirror は、カーソルの層に終わりの無い動き（cm-blink）を付けて点滅させる
  const blinks = !!layer?.getAnimations().some((m) => m.effect?.getComputedTiming().iterations === Infinity);
  let b = layer?.querySelector('.cm-cursor')?.getBoundingClientRect();
  const drawn = !!b?.height;
  if (!drawn) {
    const s = getSelection();
    if (!s.rangeCount) return { name, caret: null, blinks, drawn };
    const r = s.getRangeAt(0).cloneRange();
    r.collapse(false);
    b = r.getClientRects()[0];
  }
  return { name, caret: b ? [b.left, b.top, b.height] : null, blinks, drawn };
})()`;

// フォーカスの場所とカーソルの位置を比べる。カーソルは、x と縦の真ん中が TOL_PX の中で、点滅しないこと（Rust 版は点滅しない。
//   docs/cm-parity.md の「カーソルの点滅」。点滅すると、ホームページで絵から動く画面に替わる時に、カーソルが消えて見える）。
//   描いている時は、縦線の長さも TOL_PX の中（下の caretMismatch）。合っていれば null、違えば理由
export function focusMismatch(want, have) {
  if (want.name !== have.name) return `フォーカスが ${have.name} にある（Rust 版は ${want.name}）`;
  if (!want.caret || have.inDialog) return null;
  return caretMismatch(want, have);
}

// カーソル（have.caret・have.blinks・have.drawn）を、Rust 版の記録のカーソル（want.caret）と比べる。focusMismatch と、埋め込んだ画面の
//   触る前の見た目（embed-check.mjs。フォーカスは取らずに、カーソルだけを描く）が使う。合っていれば null、違えば理由
export function caretMismatch(want, have) {
  if (have.blinks) return 'カーソルが点滅する（Rust 版は点滅しない）';
  if (!have.caret) return 'カーソルの位置が取れない';
  const mid = (c) => c[1] + c[2] / 2;
  const dx = have.caret[0] - want.caret[0];
  const dy = mid(have.caret) - mid(want.caret);
  if (Math.abs(dx) > TOL_PX || Math.abs(dy) > TOL_PX) return `カーソルが x ${dx.toFixed(1)}・y ${dy.toFixed(1)} ずれる（Rust 版 x ${want.caret[0]}・y ${mid(want.caret).toFixed(1)}）`;
  // 縦線の長さ: Rust 版は、段の行の高さいっぱいに描く（editor/render.rs 2094〜2100 行）。描いていない時（窓が前に無い時の、選択の
  //   位置で代えた物）は、見る人に見えないので比べない（2026-12-08、図 1 で絵から替わる時に、本文の行のカーソルが 28.8px から
  //   21px に縮んで見えた。site-impl が見つけた。前はここで長さを比べていなかった）
  const dh = have.caret[2] - want.caret[2];
  if (have.drawn && Math.abs(dh) > TOL_PX) return `カーソルの縦線の長さが ${dh.toFixed(1)}px 違う（Rust 版 ${want.caret[2]}px、動く画面 ${have.caret[2].toFixed(1)}px）`;
  return null;
}

// 帯（論理ピクセル）の中で、いちばん多い色から外れる画素の数と、最初の 1 つの場所（論理ピクセル）。1 色なら null
export function seamOff(img, rect, scale) {
  const [x, y, w, h] = rect;
  const px = [];
  for (let py = Math.ceil(y * scale); py < Math.floor((y + h) * scale); py++) {
    for (let qx = Math.ceil(x * scale); qx < Math.floor((x + w) * scale); qx++) px.push([qx, py, img.at(qx, py)]);
  }
  const count = new Map();
  for (const [, , c] of px) count.set(c.join(), (count.get(c.join()) ?? 0) + 1);
  const dom = [...count.entries()].sort((a, b) => b[1] - a[1])[0][0].split(',').map(Number);
  const off = px.filter(([, , c]) => c.some((v, i) => Math.abs(v - dom[i]) > TOL_RGB));
  return off.length ? { count: off.length, at: `${Math.round(off[0][0] / scale)},${Math.round(off[0][1] / scale)}` } : null;
}

// Rust 版の部品の一覧（E2E の elements）から、部品の枠を探す。無ければ null
export function rustRect(elements, part) {
  const { rust, nth = 0 } = PARTS[part];
  const seen = elements.filter((e) => e.visible && (rust instanceof RegExp ? rust.test(e.id) : e.id === rust));
  seen.sort((a, b) => a.bounds[1] - b.bounds[1] || a.bounds[0] - b.bounds[0]);
  return seen[nth]?.bounds ?? null;
}

// 画面の中で、動く画面の部品の枠を測る式（ページの中で評価する）。部品の名前 → [x, y, w, h] か null
export function demoRectsExpression(parts) {
  const want = Object.fromEntries(parts.map((p) => [p, { sel: PARTS[p].demo, content: PARTS[p].box === 'content' }]));
  return `(() => {
    const out = {};
    for (const [name, { sel, content }] of Object.entries(${JSON.stringify(want)})) {
      const el = [...document.querySelectorAll(sel)].find((e) => { const b = e.getBoundingClientRect(); return b.width > 0 && b.height > 0; });
      const b = el && el.getBoundingClientRect();
      if (!b) { out[name] = null; continue; }
      if (!content) { out[name] = [b.x, b.y, b.width, b.height]; continue; }
      const s = getComputedStyle(el);
      const px = (k) => parseFloat(s[k]) || 0;
      const l = px('paddingLeft') + px('borderLeftWidth');
      const t = px('paddingTop') + px('borderTopWidth');
      out[name] = [b.x + l, b.y + t, b.width - l - px('paddingRight') - px('borderRightWidth'), b.height - t - px('paddingBottom') - px('borderBottomWidth')];
    }
    return out;
  })()`;
}

const hex = (c) => '#' + c.map((v) => v.toString(16).padStart(2, '0')).join('');
export const rgbOf = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));

// 枠（論理ピクセル）の中で、いちばん多い色（'#rrggbb'）。img は { w, h, at(x, y) → [r, g, b] }（物理ピクセル。tools/e2e/ink.mjs の readPng の形）。枠の縁の 1 論理ピクセルは除く（隣の物の線・にじみを拾わないため）
export function dominantColor(img, rect, scale) {
  const [x, y, w, h] = rect;
  const x0 = Math.max(0, Math.round((x + 1) * scale));
  const y0 = Math.max(0, Math.round((y + 1) * scale));
  const x1 = Math.min(img.w, Math.round((x + w - 1) * scale));
  const y1 = Math.min(img.h, Math.round((y + h - 1) * scale));
  const count = new Map();
  for (let py = y0; py < y1; py++) {
    for (let px = x0; px < x1; px++) {
      const c = img.at(px, py);
      const k = (c[0] << 16) | (c[1] << 8) | c[2];
      count.set(k, (count.get(k) ?? 0) + 1);
    }
  }
  if (!count.size) return null;
  const k = [...count.entries()].sort((a, b) => b[1] - a[1])[0][0];
  return hex([k >> 16, (k >> 8) & 255, k & 255]);
}

// 枠の差（動く画面 − Rust 版 − 既知の差。[x, y, w, h]）と、色の差（成分ごとの差のいちばん大きい物）。合わなければ理由の文を返す
export function compare(rust, demo, colorOn, known) {
  if (!demo.rect) return '動く画面に無い';
  const d = demo.rect.map((v, i) => v - rust.rect[i] - (known?.rect[i] ?? 0));
  const bad = [];
  if (d.some((v) => Math.abs(v) > TOL_PX)) bad.push('枠 ' + ['x', 'y', 'w', 'h'].map((n, i) => `${n} ${d[i] >= 0 ? '+' : ''}${Math.round(d[i] * 10) / 10}`).join(' '));
  if (colorOn && rust.color && demo.color) {
    const a = rgbOf(rust.color);
    const b = rgbOf(demo.color);
    if (a.some((v, i) => Math.abs(v - b[i]) > TOL_RGB)) bad.push(`色 ${rust.color} → ${demo.color}`);
  }
  return bad.length ? bad.join('　') : null;
}

// コードの字の色（2026-12-08、bash の -h・-U に色が付き、.sql・.gz に付いていなかった。部品の枠と地の色では見えなかった）。
//   Rust 版の記録（rust-record.json の codeInk）には、コードの行の字の帯を、物理ピクセルの列ごとに、地からいちばん遠い画素（字の芯）の
//   色で残す。動く画面では、同じ色で続く 2 字以上の固まりごとに Range で枠を取り、Rust 版の同じ列と比べる（inkMismatch）。
//   どちらの描き方でも、芯の画素は指定の色そのもの（2026-12-08 の Solarized Osaka で、合っている固まりの差は 0）。tol は、成分ごとの
//   許す差（字の形の違いで、芯が端の画素になる固まりのため。直す前の画面の色付けの違いは、3 テーマとも成分で 60 以上違った）。
//   line: Rust 版のコードの行（サンプルのメモの、1 行のコードブロック）。pad: その行の上下の、字の帯の外（editor/render.rs の
//   code_box: 言語の名前の分 26 と、下 6）。左右は、箱の線を除くため 2 論理ピクセルずつ内側にする
//   rowH: 折り返した段の高さ。この行は 2 段に折れ、折れる所が 1 語違う（Rust 版は「/backup/」の後、ブラウザーは前）ので、1 段目は列ごとに比べ、
//   2 段目は、固まりの芯の色が Rust 版の 2 段目の字にもあるかだけを見る（.sql.gz の色の違いは、これで止まる。2026-12-22）
export const CODE_INK = { scenes: ['start'], line: 'ln-14', pad: [26, 6], rowH: 22.4, tol: 24 };
const INK_MIN = 48; // これより地に近い画素（成分の差の和）は字と見なさない
const far = (c, bg) => Math.abs(c[0] - bg[0]) + Math.abs(c[1] - bg[1]) + Math.abs(c[2] - bg[2]);

// 帯（論理ピクセルの [x, y, w, h]）の、物理ピクセルの列ごとの字の芯の色。{ x0: 最初の列, bg: 地の色, ink: '#rrggbb,,#rrggbb,…'（字の無い列は空） }
export function inkProfile(img, rect, scale) {
  const [x, y, w, h] = rect;
  const bg = rgbOf(dominantColor(img, rect, scale));
  const x0 = Math.ceil(x * scale);
  const ink = [];
  for (let px = x0; px < Math.floor((x + w) * scale); px++) {
    let core = null;
    let best = INK_MIN;
    for (let py = Math.ceil(y * scale); py < Math.floor((y + h) * scale); py++) {
      const c = img.at(px, py);
      if (far(c, bg) > best) [best, core] = [far(c, bg), c];
    }
    ink.push(core ? hex(core) : '');
  }
  return { x0, bg: hex(bg), ink: ink.join(',') };
}

// 列の範囲（論理ピクセルの x と幅）の、字のある列の芯の色（[r, g, b] の並び）。左右の 2 論理ピクセルは除く（隣の字の端を拾わない
//   ため。Rust 版の字は、箱の左の線を行の幅に入れる分、動く画面より 1px 右にある）
export function inkColumns(profile, x, w, scale) {
  const cols = profile.ink.split(',');
  const out = [];
  for (let px = Math.ceil((x + 2) * scale); px < Math.floor((x + w - 2) * scale); px++) {
    if (cols[px - profile.x0]) out.push(rgbOf(cols[px - profile.x0]));
  }
  return out;
}

// 1 つの固まりの、Rust 版の列（rust。地は rustBg）と動く画面の列（demo。地は demoBg）の字の色が違えば、その文を返す。同じなら null。
//   1) 地からいちばん遠い色（芯）どうしが、成分ごとに tol の内か。
//   2) Rust 版のどの列も、地と動く画面の芯を結ぶ線の上（字の端の、薄く塗られた画素）にあるか。固まりの中の一部の字だけが別の色の
//      ときは、芯どうしは合ってしまう（2026-12-08、.sql.gz の sql と gz だけが別の色だったのを、1 だけでは見逃した）
export function inkMismatch(rust, rustBg, demo, demoBg, tol) {
  const core = (cols, bg) => cols.reduce((a, c) => (!a || far(c, bg) > far(a, bg) ? c : a), null);
  const want = core(rust, rustBg);
  const have = core(demo, demoBg);
  if (!want || !have) return `Rust 版 ${want ? hex(want) : '字が無い'} → ${have ? hex(have) : '字が無い'}`;
  if (want.some((v, i) => Math.abs(v - have[i]) > tol)) return `Rust 版 ${hex(want)} → ${hex(have)}`;
  const d = have.map((v, i) => v - rustBg[i]);
  const dd = d.reduce((s, v) => s + v * v, 0) || 1;
  let worst = null;
  let off = tol;
  for (const c of rust) {
    const a = Math.min(1, Math.max(0, c.reduce((s, v, i) => s + (v - rustBg[i]) * d[i], 0) / dd));
    const o = Math.max(...c.map((v, i) => Math.abs(v - (rustBg[i] + a * d[i]))));
    if (o > off) [off, worst] = [o, c];
  }
  return worst ? `Rust 版に ${hex(worst)} の字が混じる → 動く画面は ${hex(have)} だけ` : null;
}

// 動く画面のコードの行の、同じ色で続く 2 字以上の固まり（ページの中で評価する式）→ [{ text, rect: [x, y, w, h] }]。
//   言語の名前・コピーのボタンは字の帯の外なので、見えない字（隠した印）とともに飛ばす。1 字の固まり（. や |）は、芯が細くて測れないので見ない
export const codeRunsExpression = `(() => {
  const runs = [];
  for (const line of document.querySelectorAll('.pane.active .cm-line.cm-codeblock')) {
    const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
    let run = null;
    const end = () => {
      if (run && run.text.length >= 2) {
        const range = document.createRange();
        range.setStart(...run.from);
        range.setEnd(...run.to);
        const b = range.getBoundingClientRect();
        runs.push({ text: run.text, rect: [b.x, b.y, b.width, b.height] });
      }
      run = null;
    };
    for (let node; (node = walker.nextNode()); ) {
      const el = node.parentElement;
      if (el.closest('.cm-code-lang, .cm-copy') || !el.getClientRects().length) continue;
      const color = getComputedStyle(el).color;
      for (let i = 0; i < node.data.length; i++) {
        if (node.data[i].trim() === '') { end(); continue; }
        if (run && run.color !== color) end();
        run ??= { text: '', color, from: [node, i] };
        run.text += node.data[i];
        run.to = [node, i + 1];
      }
    }
    end();
  }
  return runs;
})()`;

// 今の Rust 版に無い、前のテーマと形（2026-12-22 の見た目「Stone」で消えた）。設定の画面・パレット・jadeDemo.setTheme に出さない。
//   作る側の一覧（../build.mjs）と別に、ここにもう一度書く（作る側が戻ったら、ここで落ちる）
export const NOT_OFFERED = { themes: ['light', 'dark', 'jade', 'jade-deep', 'solarized-osaka', 'solarized-okinawa', 'ledger'], shapes: ['frame', 'block', 'ledger'] };

// 設定の画面で、テーマの表と形の欄が見えないこと・「明暗」の選び肢と、一覧の元（themelist.js の THEMES・STANDARD_SHAPES）と、
//   パレットの「テーマ:」の項目を読む。あわせて、jadeDemo.setTheme が前のテーマの名前を断るかを見る。
//   場面の画像を撮って測った後に呼ぶ
export const offeredExpression = `(async () => {
  const list = await import(new URL('themelist.js', document.baseURI).href);
  const have = {
    old: ['#theme-table', '#shape-row'].filter((q) => document.querySelector(q)?.checkVisibility()),
    appearance: [...document.querySelectorAll('#demo-appearance option')].map((o) => o.textContent),
    themes: list.THEMES.map((t) => t.key),
    standardShapes: [...list.STANDARD_SHAPES],
    taken: [],
  };
  for (const name of ${JSON.stringify(NOT_OFFERED.themes)}) {
    if (await jadeDemo.setTheme(name).then(() => true, () => false)) have.taken.push(name);
  }
  document.querySelector('#settings-close').click();
  document.querySelector('#cmd-crumb').click();
  const input = document.querySelector('#cmd-input');
  input.value = '>テーマ: ';
  input.dispatchEvent(new Event('input', { bubbles: true }));
  await new Promise((r) => setTimeout(r, 300));
  have.palette = [...document.querySelectorAll('#cmd-list li .t')].map((e) => e.textContent).filter((t) => t.startsWith('テーマ: '));
  input.value = '>形を';
  input.dispatchEvent(new Event('input', { bubbles: true }));
  await new Promise((r) => setTimeout(r, 300));
  have.paletteShapes = [...document.querySelectorAll('#cmd-list li .t')].map((e) => e.textContent).filter((t) => t.startsWith('形を'));
  return have;
})()`;

// 選べる物が、Rust 版と同じか（rustThemes は theme_table.rs の並び。明暗は prefs.rs の Appearance）。合っていれば null、違えば理由
export function offeredMismatch(rustThemes, have) {
  const NAMES = ['システムに合わせる', 'ライト', 'ダーク'];
  const bad = [];
  if (have.old.length) bad.push(`前のテーマの表・形の欄（${have.old.join('・')}）が見えている`);
  if (have.appearance.join('・') !== NAMES.join('・')) bad.push(`明暗が ${have.appearance.join('・')}（${NAMES.join('・')} のはず）`);
  if (have.themes.join('・') !== rustThemes.join('・')) bad.push(`テーマの一覧が ${have.themes.join('・')}（${rustThemes.join('・')} のはず）`);
  if (have.standardShapes.some((k) => NOT_OFFERED.shapes.includes(k))) bad.push(`選べる形の一覧に ${have.standardShapes.join('・')} がある`);
  if (have.palette.length !== 2 || !have.palette.every((t) => NAMES.includes(t.slice('テーマ: '.length)))) bad.push(`パレットのテーマが ${have.palette.join('・') || '無い'}（今の明暗のほかの 2 つのはず）`);
  if (have.paletteShapes.length) bad.push(`パレットに ${have.paletteShapes.join('・')} がある`);
  if (have.taken.length) bad.push(`jadeDemo.setTheme が ${have.taken.join('・')} を断らない`);
  return bad.length ? bad.join('、') : null;
}
