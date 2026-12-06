// Electron 版の test/e2e/selection.test.js を書き起こしたもの。選択範囲の色が、背景色のある部品（コードブロック・数式・コールアウトの行、
//   表の見出し、インラインコード・タグ・伏せ字）に隠れないこと。
//   Electron 版は画面を撮って、決めた点の画素の色を見る。jade-rs の E2E は窓を隠して描くので撮った画面が無く、
//   前の描画で描いた四角の地を、描いた順に重ねた色で見る（apps/jade-gpui/src/app/e2e/areas/selection.rs の colors）。
//   部品の位置は、Electron 版の要素の枠（getBoundingClientRect）の代わりに、本文の位置の字を包む四角（描いた四角）で求める。
//   「テーマを切り替えると、Mermaid の図もそのテーマの色で描き直す」は、図（色つきの絵として描く）の画素を読む（app.pixels）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, known, X, waitUntil } from '../lib.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const DOC = [
  '先頭',
  '',
  '文 `インライン` と #タグ の行',
  '',
  '> [!NOTE] 補足',
  '> 本文',
  '',
  '```js',
  'const a = 1;',
  '```',
  '',
  '| 列A | 列B |',
  '|---|---|',
  '| `code` | y |',
  '',
  '$$',
  'x^2',
  '$$',
  '',
  'password: abc123',
  '',
  '```mermaid',
  'graph LR',
  '  A-->B',
  '```',
  '',
  '最後の行',
  '',
].join('\n');

const dist = (a, b) => Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]);
// 本文の行の番号（0 から）の、行の頭の位置
const lineStart = (ix) => DOC.split('\n').slice(0, ix).join('\n').length + (ix > 0 ? 1 : 0);

describe('選択範囲の色が書式の部品に隠れない', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'サンプル.md': DOC } });
    // 文書の全体が 1 画面に入るよう、縦に長い窓にする
    await app.resize(1200, 1800);
    await app.openMemo('サンプル');
    await app.waitFor((s) => !!s.editing?.cells['11:0'], { timeout: 15000, message: '表が描かれません' });
    // 数式（17 行目の $$）が画像になるまで待つ。できるまでは記号のまま字で描くので、重いときは、数式が記号の表示に
    //   なるかを見るケースが、できる前の字の行を見て進み、その後にできた画像で行が消えて落ちていた
    await waitUntil(
      async () => (await app.painted('#pane-l')).images.length > 0 && !(await app.state()).editing.lines.some((l) => l.ix === 16),
      { timeout: 15000, message: '数式が画像になりません' },
    );
    // 数式・図の画像は後から描けて、下の行の位置がずれる。行の位置が 300ms 変わらなくなるまで待つ
    let last = '';
    await waitUntil(async () => {
      const now = JSON.stringify((await app.state()).editing.lines.map((l) => l.rect));
      const same = now === last;
      last = now;
      if (!same) await sleep(300);
      return same;
    }, { timeout: 15000, message: '行の位置が落ち着きません' });
  });
  after(() => app?.kill());

  const setPrefs = async (prefs) => {
    await app.setPrefs(prefs);
  };
  const selectionColor = async () => (await app.state()).selection.selection;
  const pixels = (points) => app.area('selection', 'colors', { points });

  // 本文の位置 pos の字の真ん中
  async function charCenter(pos) {
    const p = await waitUntil(() => app.point(pos), { message: `位置 ${pos} の行が描かれない` });
    const q = await app.point(pos + 1);
    return { x: (p.x + (q ? q.x : p.x + 8)) / 2, y: p.y + p.h / 2 };
  }
  // 本文の位置 pos の字を包む札 [x, y, w, h]。テーマを変えた直後や、数式・図の画像が後から描けた直後は、
  //   行の位置が動いて、求めた字の位置に札が無いことがある。字の位置から求め直して、札が見つかるまで待つ
  async function pillAt(pos) {
    return waitUntil(async () => {
      const c = await charCenter(pos);
      const { quads } = await app.send('painted', { x: c.x, y: c.y, w: 1, h: 1 });
      const hit = quads.filter((q) => q.background && pill(q)).sort((a, b) => a.bounds[2] * a.bounds[3] - b.bounds[2] * b.bounds[3]);
      return hit.length > 0 ? hit[0].bounds : null;
    }, { message: `位置 ${pos} の字を包む札がありません` });
  }
  // 字を包む札（インラインコード・タグ・伏せ字）: 行より低く、行の幅より狭い四角（帳面は角が丸くない）
  const pill = (q) => q.bounds[2] < 300 && q.bounds[3] < 60;
  const rect = ([x, y, w, h]) => ({ left: x, top: y, right: x + w, bottom: y + h, width: w, height: h });
  const mid = (r) => r.top + r.height / 2;

  // 行の箱（Electron 版の .cm-line の枠）。地のある行（コードブロック・コールアウト）は、行の字を包む、行の幅いっぱいで
  //   行の 3 倍より低い四角。地の無い行は、描いた行の字の枠（editing.lines の rect）
  async function lineRect(ix, col = 0) {
    const s = await app.waitFor((s) => s.editing?.lines.some((l) => l.ix === ix), { message: `${ix + 1} 行目が描かれない` });
    const t = s.editing.lines.find((l) => l.ix === ix).rect;
    const c = await charCenter(lineStart(ix) + Math.max(0, DOC.split('\n')[ix].search(/\S/)) + col);
    const { quads } = await app.send('painted', { x: c.x, y: c.y, w: 1, h: 1 });
    const box = quads
      .filter((q) => q.background && q.bounds[2] > 300 && q.bounds[3] < t[3] * 3)
      .sort((a, b) => a.bounds[2] * a.bounds[3] - b.bounds[2] * b.bounds[3])[0];
    return rect(box ? box.bounds : t);
  }

  // 部品の中の、文字の無い所（余白・背景）の点
  async function points() {
    const s = await app.state();
    const code = rect(await pillAt(DOC.indexOf('インライン')));
    const tag = rect(await pillAt(DOC.indexOf('タグ')));
    const secret = rect(await pillAt(DOC.indexOf('abc123')));
    const th = rect(s.editing.cells['11:0']);
    const td = rect(s.editing.cells['13:0']);
    // コードブロック・コールアウトの行の箱
    const codeLine = await lineRect(8, 2);
    const callout = await lineRect(4, 2);
    // 表の中のインラインコード（セルの中の札）
    const tcodeQuads = (await app.send('painted', { x: td.left, y: td.top, w: td.width, h: td.height })).quads.filter((q) => q.background && pill(q) && q.bounds[2] < td.width - 4);
    assert.ok(tcodeQuads.length > 0, '表の中のインラインコードの地がありません');
    const tcode = rect(tcodeQuads[0].bounds);
    return {
      inlineCode: [code.left + 2, mid(code)], // 左の余白（padding 4px）
      tag: [tag.left + 3, mid(tag)], // 左の余白（padding .45em）
      secret: [secret.left + 1, secret.top + 2], // 伏せ字の札の左上（●の無い所）
      th: [th.right - 3, th.top + 3], // 見出しのセルの右上（文字の無い所）
      // 行・表の左端の帯
      codeStrip: [codeLine.left + 2, mid(codeLine)],
      // 左の線（3px）の内側。高さは行の 3/4
      calloutStrip: [callout.left + 4, callout.top + callout.height * 0.75],
      tableStrip: [td.left + 2, mid(td)],
      // 表の中のインラインコード: 余白と、文字の後ろ（文字の上端あたり）。選んだときに同じ色合いになるか
      tableCodePad: [tcode.left + 1, mid(tcode)],
      tableCodeText: [tcode.left + tcode.width / 2, tcode.top + 2],
    };
  }

  // 先頭から末尾まで、マウスでドラッグする（押したまま止める。ドラッグ中は記号を出し入れしないので、部品の位置は変わらない）
  async function dragAll() {
    const s = await app.state();
    const lines = s.editing.lines;
    const a = lines[0].rect;
    const b = lines[lines.length - 1].rect;
    const pos = { x1: a[0] + 1, y1: a[1] + a[3] / 2, x2: b[0] + 1, y2: b[1] + b[3] / 2 };
    await app.mouse('down', pos.x1, pos.y1);
    for (let i = 1; i <= 10; i++) await app.mouse('move', pos.x1 + ((pos.x2 - pos.x1) * i) / 10, pos.y1 + ((pos.y2 - pos.y1) * i) / 10, { button: 'left' });
    await sleep(200);
    return pos;
  }

  const CASES = [
    // すりガラス（windowGlass）は全テーマで使えるので、どのテーマも両方で確かめる
    ...['light', 'dark', 'solarized-osaka', 'solarized-okinawa', 'ledger'].flatMap((theme) => [
      { name: `${theme}（すりガラス）`, prefs: { theme, windowGlass: true } },
      { name: `${theme}（不透明）`, prefs: { theme, windowGlass: false } },
    ]),
  ];
  for (const c of CASES) {
    it(
      `${c.name}: ドラッグ中、表の見出し・インラインコード・タグ・伏せ字の背景まで選択の色が付く`,
      async () => {
        await setPrefs(c.prefs);
        await app.select(0, 0);
        await sleep(300);
        const pts = await points();
        const names = Object.keys(pts);
        const before = await pixels(names.map((k) => pts[k]));
        const pos = await dragAll();
        try {
          const sel = await selectionColor();
          const during = await pixels(names.map((k) => pts[k]));
          const pad = during[names.indexOf('tableCodePad')];
          const text = during[names.indexOf('tableCodeText')];
          assert.ok(dist(pad, text) < 12, `表の中のインラインコードで、余白と文字の後ろの色が違います（余白 ${pad} / 文字の後ろ ${text}）`);
          names.forEach((k, i) => {
            if (k.startsWith('tableCode')) return;
            if (k === 'th' || k.endsWith('Strip')) assert.ok(dist(during[i], X(sel, [999, 999, 999])) < 12, `${k} に選択の色が付いていません（${during[i]} / 選択の色 ${sel}）`);
            else assert.ok(dist(during[i], before[i]) > 20, `${k} の背景が、選ぶ前と変わっていません（前 ${before[i]} / 後 ${during[i]}）`);
          });
        } finally {
          await app.mouse('up', pos.x2, pos.y2);
        }
      },
    );

    it(
      `${c.name}: すべて選ぶと、コードブロック・数式・コールアウトの行の余白も選択の色になる`,
      async () => {
        await setPrefs(c.prefs);
        await app.select(0, DOC.length);
        // 数式（$$ の中の「x^2」の行）が、画像ではなく記号の表示（字を並べた行）になる。起きないと分かっているので、待つのは短く
        await app.waitFor((s) => s.editing.lines.some((l) => l.ix === 16 && l.text === X('x^2', '（外した値）')), { timeout: 2000, message: '数式が記号の表示になりません' });
        await sleep(200);
        const sel = await selectionColor();
        const lines = [];
        for (const [s, ix] of [['.cm-codeblock', 8], ['.cm-math-src', 16], ['.cm-callout', 4]]) {
          const r = await lineRect(ix, 1);
          // 行の左の余白（コールアウトは左の線 3px の内側）と、左端の帯
          lines.push([s, [r.left + 7, mid(r)]], [s + ' の左端', [r.left + (s === '.cm-callout' ? 4 : 2), mid(r)]]);
        }
        const got = await pixels(lines.map(([, p]) => p));
        lines.forEach(([s], i) => assert.ok(dist(got[i], sel) < 12, `${s} の行の余白が選択の色になっていません（${got[i]} / 選択の色 ${sel}）`));
      },
    );
  }

  // 設定「カーソルのある行を強調する」: 強調は選択の色より下に敷くので、選んだ所は選択の色のまま。
  //   コードブロックの行では、コードの地の色の上に重ねる（地の色を消さない）
  for (const theme of ['light', 'dark', 'solarized-osaka', 'solarized-okinawa', 'ledger']) {
    it(
      `${theme}: カーソルの行の強調は、行に色を付け（帳面は下の罫）、選択の色とコードブロックの地の色を隠さない`,
      async () => {
        await setPrefs({ theme, windowGlass: false, activeLine: false });
        // 行の中の、文字の無い所（行の真ん中）と、左端の帯と、行の下端。n は行の番号（1 から）
        //   行の箱は、強調をオフにして初めて測ったときのものを使う（強調の地も行の幅いっぱいの四角なので、オンで測ると箱が変わる）
        const boxes = new Map();
        const at = async (n) => {
          if (!boxes.has(n)) boxes.set(n, await lineRect(n - 1));
          const r = boxes.get(n);
          return { empty: [r.left + r.width / 2, mid(r)], strip: [r.left + 2, mid(r)], rule: [r.left + r.width / 2, r.bottom - 0.5] };
        };
        const put = (from, to = from) => app.select(from, to);
        try {
          // 1 行目（「先頭」）と、コードブロックの中の行（9 行目）にカーソルを置いたときの色。強調のオン・オフで比べる
          const look = async (on) => {
            await setPrefs({ activeLine: on });
            await put(0);
            await app.waitFor((s) => s.editing.prefs.activeLine === on, { message: '強調の切り替えが編集欄に届きません' });
            await sleep(50);
            const first = await at(1);
            const [lineEmpty, lineRule] = await pixels([first.empty, first.rule]);
            await put(lineStart(8));
            await sleep(50);
            const code = await at(9);
            const [codeEmpty, codeRule] = await pixels([code.empty, code.rule]);
            return { lineEmpty, codeEmpty, lineRule, codeRule };
          };
          const off = await look(false);
          const on = await look(true);
          if (theme === 'ledger') {
            // 帳面は塗らずに、行の下に罫を 1 本引く
            assert.ok(dist(on.lineEmpty, off.lineEmpty) <= 6, `帳面で、カーソルの行が塗られています（オフ ${off.lineEmpty} / オン ${on.lineEmpty}）`);
            assert.ok(dist(on.lineRule, off.lineRule) > 60, `帳面で、カーソルの行の下に罫が引かれません（オフ ${off.lineRule} / オン ${on.lineRule}）`);
            assert.ok(dist(on.codeRule, off.codeRule) > 60, `帳面で、コードブロックのカーソルの行の下に罫が引かれません（オフ ${off.codeRule} / オン ${on.codeRule}）`);
          } else {
            assert.ok(dist(on.lineEmpty, off.lineEmpty) > X(6, 1e9), `カーソルの行に色が付きません（オフ ${off.lineEmpty} / オン ${on.lineEmpty}）`);
            assert.ok(dist(on.codeEmpty, off.codeEmpty) > 6, `コードブロックのカーソルの行に色が付きません（オフ ${off.codeEmpty} / オン ${on.codeEmpty}）`);
          }
          assert.ok(dist(on.codeEmpty, off.codeEmpty) < X(60, -1), `コードブロックの地の色が消えています（オフ ${off.codeEmpty} / オン ${on.codeEmpty}）`);
          // 選んだ所（カーソルの行の中）は選択の色のまま。下の行から上へ選び、カーソル（選択の先）をその行に置く
          const sel = await selectionColor();
          await put(lineStart(2), lineStart(0));
          await sleep(50);
          const [firstSel] = await pixels([(await at(1)).empty]);
          assert.ok(dist(firstSel, sel) < 12, `カーソルの行で、選んだ所が選択の色になりません（${firstSel} / 選択の色 ${sel}）`);
          await put(lineStart(10), lineStart(8));
          await sleep(50);
          const code = await at(9);
          const [codeSel, codeStrip] = await pixels([code.empty, code.strip]);
          assert.ok(dist(codeSel, sel) < 12, `コードブロックのカーソルの行で、選んだ所が選択の色になりません（${codeSel} / 選択の色 ${sel}）`);
          assert.ok(dist(codeStrip, sel) < 12, `コードブロックのカーソルの行で、左端の帯が選択の色になりません（${codeStrip} / 選択の色 ${sel}）`);
        } finally {
          await setPrefs({ activeLine: false });
        }
      },
    );
  }

  // 図の色: 描いた図（色つきの絵）の画素の、多い順の色。Electron 版は図の .node の塗りを見る。jade-rs の図は
  //   見えない WebView2 が描いた画像なので、描いた画素で見る（地の色も含めた、多い色の並びが変われば、図をテーマの色で描き直した）
  async function diagramColors() {
    const { images } = await waitUntil(async () => {
      const p = await app.painted('#pane-l');
      return p.images.length ? p : null;
    }, { timeout: 20000, message: 'Mermaid の図が描かれません' });
    const [x, y, w, h] = images[0].visible;
    const px = await app.pixels({ x, y, w, h });
    const count = new Map();
    for (let i = 0; i < px.data.length; i += 4) {
      const c = [0, 1, 2].map((k) => px.data[i + k] >> 4).join(','); // 近い色はまとめる
      count.set(c, (count.get(c) ?? 0) + 1);
    }
    return [...count].sort((a, b) => b[1] - a[1]).slice(0, 3).map(([c]) => c).join(' ');
  }

  it('テーマを切り替えると、Mermaid の図もそのテーマの色で描き直す', async () => {
    await app.select(0);
    await setPrefs({ theme: 'light' });
    const light = await diagramColors();
    await setPrefs({ theme: 'dark' });
    await waitUntil(async () => (await diagramColors()) !== light, { timeout: 20000, message: 'ダークへ切り替えても、図の色が変わりません' });
    await setPrefs({ theme: 'light' });
    await waitUntil(async () => (await diagramColors()) === X(light, '外した値'), { timeout: 20000, message: 'ライトへ戻しても、図の色が戻りません' });
  });
});
