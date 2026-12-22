// 画面の形の崩れを、描いた物の記録（app.elements の要素の枠・app.painted の字）から機械で見つける（prefs-layout.test.mjs）。
//   どの崩れも「既定の設定で出なかった印が、設定を変えたら出た」で落とす（layoutDiff）。既定の設定でも出る印（帳面の縦書きの欄名・
//   スクロールで切れた行・わざと外へ出す吹き出しなど）は、同じ画面・同じ幅の既定の設定の印に含まれるので、落とさない。
//   見る崩れ:
//   - 縦に並ぶ: 1 つの字の並び（描いた順に続く字）が、1 字ずつ真下へ折り返して 3 段以上になる（欄が 1 字の幅に潰れた。
//     2026-12-02 にユーザーが見つけた、折り返しをオフにしたヘルプのコールアウトの題）
//   - はみ出し: 要素の見えている枠が、いちばん近い祖先の要素の見えている枠の外へ出る
//   - 重なり: 同じ親の子どうしの、見えている枠が重なる
//   - 窓の外: 見えている枠が窓の外へ出る
//   - 字が切れる: 字の上下が、その字を入れた低い要素（帯・ボタン・1 行の欄。字の高さの 2.5 倍まで）で切り抜かれる

// 1 画素より大きい差だけを見る（論理 px。倍率 1.25 の 1 画素は 0.8px）
const EPS = 1.5;

// id の数（行の番号・ハッシュ）を伏せる。同じ種類の要素を、数によらず同じ印にする
export const normPath = (path) => path.replace(/\d+/g, '#');
// 印の名前: 親の id と要素の id（道筋の全部で名付けると、スクロールの入れ物（page-sb）の有無・分割（panes）で名前が変わり、
//   既定の設定の同じ要素と見分けられなかった）
const nameOf = (e, p) => normPath(p ? `${p.id}>${e.id}` : e.id);
// 重なりに数えない物（上に浮かせる作り）: 仕切りのつまみ（隣の区画にかぶせて、押しやすくしている）、本文の右下の文字数の札
//   （e-status）、表の右上の「Markdown で編集」のボタン（jade-table-md。表の角に重ね、乗せたときだけ見える）
const GRIP = /splitter$|^e-status$|^jade-table-md-\d+$/;
// はみ出しに数えない物: 行の左の余白に出す折りたたみの矢印（fold-toggle）、コードブロックの上の端に載せる言語の札とコピーの
//   ボタン（code-lang・code-copy）、表の角に浮かせる「Markdown で編集」のボタン（jade-table-md）。どれも、行の枠の外に置く作り
const OUTSIDE_OK = /^(fold-toggle|code-lang|code-copy|jade-table-md)/;

const right = (b) => b[0] + b[2];
const bottom = (b) => b[1] + b[3];
const containsPoint = (b, x, y) => x >= b[0] && x <= right(b) && y >= b[1] && y <= bottom(b);
const area = (b) => b[2] * b[3];

// 字（数字・空白・記号だけの並びは除く。行番号・表の罫線などを、縦に並ぶ字と取り違えない）
const isWordChar = (t) => !!t && /[\p{L}]/u.test(t);

// 描いた順に続く字のうち、1 字ずつ真下へ並ぶ物（3 段以上）を探す。[{ text, x, y }]
export function stackedRuns(glyphs) {
  const gs = glyphs.filter((g) => g.font && g.font.text && g.visible).sort((a, b) => a.order - b.order || a.bounds[1] - b.bounds[1] || a.bounds[0] - b.bounds[0]);
  const out = [];
  let run = [];
  const flush = () => {
    if (run.length >= 3 && run.filter((g) => isWordChar(g.font.text)).length >= 3) {
      out.push({ text: run.map((g) => g.font.text).join(''), x: Math.round(run[0].bounds[0]), y: Math.round(run[0].bounds[1]) });
    }
    run = [];
  };
  for (const g of gs) {
    const prev = run[run.length - 1];
    if (prev) {
      const dx = Math.abs(g.bounds[0] - prev.bounds[0]);
      const dy = g.bounds[1] - prev.bounds[1];
      const h = Math.max(prev.bounds[3], g.bounds[3], 1);
      // 真下の次の段（字の幅の半分より左右にずれず、字の高さの 0.6〜2.6 倍下）
      if (dx <= Math.max(prev.bounds[2], g.bounds[2]) * 0.5 && dy >= h * 0.6 && dy <= h * 2.6) {
        run.push(g);
        continue;
      }
      flush();
    }
    run = [g];
  }
  flush();
  return out;
}

// 1 つの画面の、崩れの印の一覧（[{ kind, key, detail }]）。els: app.elements('') の結果、glyphs: app.painted の glyphs、
//   view: 窓の大きさ [w, h]
export function layoutMarks(els, glyphs, view) {
  // スクロールバーの枠（id が -sb で終わる）は、中身と同じ所を占める入れ物なので、比べない
  els = els.filter((e) => !e.id.endsWith('-sb'));
  const shown = els.filter((e) => e.visible && e.visible[2] > 0.5 && e.visible[3] > 0.5);
  const byPath = new Map(shown.map((e) => [e.path, e]));
  const parentOf = (e) => {
    const parts = e.path.split('/');
    for (let i = parts.length - 1; i > 0; i--) {
      const p = byPath.get(parts.slice(0, i).join('/'));
      if (p) return p;
    }
    return null;
  };
  const marks = [];
  const add = (kind, key, detail) => marks.push({ kind, key: `${kind}:${key}`, detail });
  const [W, H] = view;
  for (const e of shown) {
    const v = e.visible;
    const sides = [v[0] < -EPS && '左', v[1] < -EPS && '上', right(v) > W + EPS && '右', bottom(v) > H + EPS && '下'].filter(Boolean);
    if (sides.length) add('窓の外', nameOf(e, parentOf(e)), `${e.path} が窓の${sides.join('・')}へ出る（${v.map((n) => Math.round(n)).join(',')}）`);
    const p = parentOf(e);
    if (p && !OUTSIDE_OK.test(e.id)) {
      const pv = p.visible;
      const out = [v[0] < pv[0] - EPS && '左', v[1] < pv[1] - EPS && '上', right(v) > right(pv) + EPS && '右', bottom(v) > bottom(pv) + EPS && '下'].filter(Boolean);
      if (out.length) add('はみ出し', nameOf(e, p), `${e.path} が親 ${p.id} の${out.join('・')}へ出る（子 ${v.map((n) => Math.round(n)).join(',')}・親 ${pv.map((n) => Math.round(n)).join(',')}）`);
    }
  }
  // 重なり: 同じ親の子どうし
  const kids = new Map();
  for (const e of shown) {
    const p = parentOf(e);
    const k = p ? p.path : '';
    if (!kids.has(k)) kids.set(k, []);
    kids.get(k).push(e);
  }
  for (const list of kids.values()) {
    for (let i = 0; i < list.length; i++) {
      for (let j = i + 1; j < list.length; j++) {
        const a = list[i].visible;
        const b = list[j].visible;
        const w = Math.min(right(a), right(b)) - Math.max(a[0], b[0]);
        const h = Math.min(bottom(a), bottom(b)) - Math.max(a[1], b[1]);
        if (w > EPS && h > EPS && !GRIP.test(list[i].id) && !GRIP.test(list[j].id)) {
          const pair = [normPath(list[i].id), normPath(list[j].id)].sort().join('|');
          add('重なり', pair, `${list[i].path} と ${list[j].id} が ${Math.round(w)}×${Math.round(h)}px 重なる`);
        }
      }
    }
  }
  // 字が切れる: 字の上下を、字を入れた低い要素が切る
  for (const g of glyphs) {
    if (!g.font || !g.visible || !g.font.text || !/\S/.test(g.font.text)) continue;
    const cut = g.visible[3] < g.bounds[3] - EPS;
    if (!cut) continue;
    const cx = g.bounds[0] + g.bounds[2] / 2;
    const cy = g.visible[1] + g.visible[3] / 2;
    //   字を入れた要素: 字の真ん中と、字の左右の幅をまるごと含む、いちばん小さい要素（字より狭いアイコンのボタンを取らない）
    const holder = shown
      .filter((e) => !GRIP.test(e.id) && containsPoint(e.visible, cx, cy) && e.bounds[0] <= g.bounds[0] + EPS && right(e.bounds) >= right(g.bounds) - EPS)
      .sort((a, b) => area(a.visible) - area(b.visible))[0];
    //   切れたのが、字を入れた要素そのものの高さが字に足りないから（字が要素の枠の上下へ出る）のときだけ数える。スクロールの端で
    //   半分見えている行・セルは、要素の枠の中に字が収まっていて、外の入れ物が切っているだけ
    const over = holder && (g.bounds[1] < holder.bounds[1] - EPS || bottom(g.bounds) > bottom(holder.bounds) + EPS);
    if (over && holder.bounds[3] <= g.bounds[3] * 2.5) add('字が切れる', nameOf(holder, parentOf(holder)), `${holder.path} の中の「${g.font.text}」の上下が切れる（字の高さ ${Math.round(g.bounds[3])}px・見えている ${Math.round(g.visible[3])}px・欄の高さ ${Math.round(holder.visible[3])}px）`);
  }
  for (const r of stackedRuns(glyphs)) add('縦に並ぶ', r.text, `「${r.text}」が 1 字ずつ縦に並ぶ（${r.x},${r.y} から）`);
  return marks;
}

// 既定の設定でも出る、わざとの作りの印（印の key → 訳）。既定の設定の画面は、これと既知の崩れのほかに印を出さない
export const BY_DESIGN = new Map([
  ['はみ出し:list-box>list-label', '窓枠の一覧の名前は、枠の上の線に載せる（shapes.css）'],
  ['はみ出し:list-box>list-pos', '窓枠の一覧の件数は、枠の下の線に載せる'],
  ['重なり:list-pos|side-blank', '一覧の件数は、一覧の下の線に重ねる'],
  ['はみ出し:main>side-splitter', 'サイドバーの仕切りのつまみは、境の左右にかぶせる'],
  // 一番上の段（アプリバーを無くした形）: 左の持ち場（サイドバーのトグル）と窓の持ち場（窓のボタン）は、窓の角に絶対位置で
  //   浮かせる（titlebar.rs の render_top_corner・render_top_controls）。下のサイドバー・ペインの段は、その幅を空けて並べる。
  //   タブ・＋・鍵・分割を閉じるが持ち場に入らないことは、topbar.mjs の topRowProblems（keepOut）が見る。サイドバーを畳んだ
  //   ときは、トグルが本文の区画（main）の上に乗る
  ['重なり:sidebar|top-corner', '左の持ち場は窓の左上に浮かせる。サイドバーの頭の段はその幅を空ける（topbar.mjs が見る）'],
  ['重なり:main|top-corner', 'サイドバーを畳むと、左の持ち場は本文の区画の左上に乗る。タブの段はその幅を空ける（topbar.mjs が見る）'],
  ['重なり:main|win-zone', '窓の持ち場は窓の右上に浮かせる。タブの段はその幅を空ける（topbar.mjs が見る）'],
  // Ctrl+P: 窓の全体に幕を敷き、その上の真ん中に箱を浮かせる（quick.rs の render_palette）
  ...['main', 'sidebar', 'win-zone', 'top-corner', 'quick-results'].map((id) => [`重なり:${[id, 'quick-veil'].sort().join('|')}`, 'Ctrl+P の幕は、窓の全体に重ねる']),
  ...['main', 'sidebar', 'win-zone'].map((id) => [`重なり:${[id, 'quick-results'].sort().join('|')}`, 'Ctrl+P の箱は、窓の真ん中に浮かせる']),
  ['重なり:pane-divider|pane-l', '分割の仕切りは、ペインの境にかぶせる'],
  ['重なり:pane-divider|pane-r', '分割の仕切りは、ペインの境にかぶせる'],
  // 設定画面は、窓の全体に重ねる
  ['重なり:main|set-page-#', '設定画面は窓の全体に重ねる'],
  ['重なり:set-page-#|sidebar', '設定画面は窓の全体に重ねる'],
  ['重なり:set-body|sidebar', '設定画面は窓の全体に重ねる'],
  ['重なり:main|set-close', '設定画面は窓の全体に重ねる'],
  ['重なり:main|set-body', '設定画面は窓の全体に重ねる'],
  // Ctrl+F の帯は、本文の右上に重ねる（style.css 833 行の #findbar。position: absolute）
  ...['find-case', 'find-close', 'find-count', 'find-input', 'find-next', 'find-prev', 'find-regex', 'find-toggle-replace'].map((id) => [`重なり:${id}|path-row`, '狭いペインでは、Ctrl+F の帯が、題の上のフォルダの行に重なる']),
  ...['find-case', 'find-close', 'find-count', 'find-input', 'find-next', 'find-prev', 'find-regex', 'find-toggle-replace'].map((id) => [`重なり:${id}|title-field`, 'Ctrl+F の帯は本文の右上に重ねる（style.css 833 行）']),
]);

// 既定の設定の印 base に無い印（同じ印は 1 つにまとめる）
export function layoutDiff(base, marks) {
  const known = new Set(base.map((m) => m.key));
  const seen = new Set();
  return marks.filter((m) => !known.has(m.key) && !seen.has(m.key) && seen.add(m.key));
}
