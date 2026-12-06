// （jade-rs）秘密の値の伏せ字（R102）。Electron 版は、カーソルのある行（記号を見せる行）のほかは、設定によらず値を伏せる
//   （renderer/livepreview.js 435〜437 行の secretRevealLines と cm-masked。reveal.js 62 行。「Markdown の記号を常に表示する」は
//   伏せ字に関わらない）。2.0.0 では、記号を常に見せる設定のとき、本文の「パスワード: 値」が伏せずに見えた
//   （2026-11-30 の目で見るレビューの D1。ユーザーはこの設定で、パスワードを書いたメモを使っている）
//   確かめ方: 窓全体に描いた字（字ごとの文字）を行に並べ、秘密の値が 1 か所も現れないこと
import assert from 'node:assert/strict';
import { describe, it, before, after, App } from '../lib.mjs';

// 伏せる値（ほかの所に出ない字の並びにする。英数字と「-」だけなので、伏せた字の「•」と取り違えない）
const SECRETS = [
  'hunter2-secret-value',
  'listsecretvalue',
  'tasksecretvalue',
  'quotesecretvalue',
  'calloutsecretvalue',
  'tablesecretvalue',
];
// Electron 版を同じメモ・記号を常に見せる設定で撮った見え方（.audit/secret-mask/electron-marks-on.png）:
//   リストの行は「- 」の字だけ（左に丸の記号を足さない）、タスクの行・引用・コールアウトの題の行も伏せる、
//   コールアウトの題の行は記号の字のまま（種類の札を描かない）、見出しの行は伏せない（secrets.js 79 行）
const MEMO = [
  '先頭の行',
  '',
  'パスワード: hunter2-secret-value',
  '- token: listsecretvalue',
  '- ふつうの項目',
  '- [ ] password: tasksecretvalue',
  '> api key: quotesecretvalue',
  '',
  '> [!NOTE] password: calloutsecretvalue',
  '',
  '> [!NOTE] ふつうの題',
  '',
  '## password: headingvalue',
  '',
  '| 項目 | 値 |',
  '|---|---|',
  '| password | tablesecretvalue |',
  '',
].join('\n');

// 設定の組。ユーザーの組（ブロック・記号を常に見せる・書式ツールバー・行番号）と、その一部だけを変えたもの
const CONFIGS = [
  { alwaysShowMarks: false },
  { alwaysShowMarks: true },
  { alwaysShowMarks: true, activeLine: true },
  { alwaysShowMarks: true, lineNumbers: true, formatBar: true },
  { alwaysShowMarks: true, lineNumbers: true, formatBar: true, activeLine: true, shape: 'block', theme: 'dark' },
  { alwaysShowMarks: false, lineNumbers: true, formatBar: true, shape: 'block', theme: 'dark' },
];

// 窓全体に描いた字を、上から 1 行ずつの文字にする（字の下端が字の大きさの 6 割より離れたら別の行。左から並べる）
async function paintedRows(app) {
  const { glyphs } = await app.painted({ x: 0, y: 0, w: 10000, h: 10000 });
  const chars = glyphs
    .filter((g) => g.font?.text)
    .map((g) => ({ x: g.bounds[0], bottom: g.bounds[1] + g.bounds[3], size: g.font.size, t: g.font.text }))
    .sort((a, b) => a.bottom - b.bottom || a.x - b.x);
  const rows = [];
  for (const c of chars) {
    const row = rows.at(-1);
    if (row && c.bottom - row.bottom <= c.size * 0.6) row.chars.push(c);
    else rows.push({ bottom: c.bottom, chars: [c] });
  }
  return rows.map((r) => r.chars.sort((a, b) => a.x - b.x).map((c) => c.t).join(''));
}

// 編集欄に描いた行（隠した記号は含まず、伏せ字は伏せた字のまま）
const drawn = (s) => (s.share.editor?.lines ?? []).map((l) => l.text);

describe('（jade-rs）秘密の値の伏せ字', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '秘密.md': MEMO } });
    await app.openMemo('秘密');
  });
  after(() => app?.close());

  it('（jade-rs）カーソルの無い行の秘密の値は、記号を常に見せる設定でも、ほかの設定の組でも、画面に 1 字も描かない', async () => {
    const bad = [];
    for (const cfg of CONFIGS) {
      await app.setPrefs(cfg);
      await app.select(0);
      await app.waitFor((s) => s.doc.selection[1] === 0 && drawn(s).some((l) => l.includes('先頭の行')), {
        message: '本文が描かれません',
      });
      // 設定を変えると描き直す。描き終えるのを少し待ってから読む
      await new Promise((r) => setTimeout(r, 300));
      const rows = await paintedRows(app);
      const lines = drawn(await app.state());
      for (const v of SECRETS) {
        if (rows.some((r) => r.includes(v)) || lines.some((l) => l.includes(v))) bad.push(`${JSON.stringify(cfg)}: ${v}`);
      }
    }
    assert.deepEqual(bad, []);
  });

  it('（jade-rs）カーソルを置いた行では、記号を常に見せる設定でも、値を見せて編集できる（ほかの行は伏せたまま）', async () => {
    await app.setPrefs({ alwaysShowMarks: true });
    const pos = MEMO.indexOf('hunter2') + 2;
    await app.select(pos);
    const s = await app.waitFor((s) => s.doc.selection[1] === pos && drawn(s).some((l) => l.includes('hunter2-secret-value')), {
      message: 'カーソルの行で値が見えません',
    });
    const lines = drawn(s);
    for (const v of ['listsecretvalue', 'quotesecretvalue']) {
      assert.ok(!lines.some((l) => l.includes(v)), `カーソルの無い行の ${v} が見える`);
    }
  });

  it('（jade-rs）カーソルが表の見出しの行にあって表を記号で出すとき、ほかの行の秘密のセルは伏せたまま（カーソルの行だけ外す）', async () => {
    const bad = [];
    for (const alwaysShowMarks of [false, true]) {
      await app.setPrefs({ alwaysShowMarks });
      const head = MEMO.indexOf('| 項目') + 3;
      await app.select(head);
      // 表を記号のまま出す（見出しの行が、記号「|」の付いた字で描かれる）
      const s = await app.waitFor((s) => s.doc.selection[1] === head && drawn(s).some((l) => l.includes('| 項目')), {
        message: '表が記号のまま出ません',
      });
      if (drawn(s).some((l) => l.includes('tablesecretvalue'))) bad.push(`alwaysShowMarks=${alwaysShowMarks}`);
      // カーソルを秘密のセルの行に置くと、その行だけ外す（Electron 版の activeLines）
      const cell = MEMO.indexOf('tablesecretvalue') + 2;
      await app.select(cell);
      await app.waitFor((s) => s.doc.selection[1] === cell && drawn(s).some((l) => l.includes('tablesecretvalue')), {
        message: `秘密のセルの行で値が見えません（alwaysShowMarks=${alwaysShowMarks}）`,
      });
    }
    assert.deepEqual(bad, [], '表の別の行にカーソルがあるのに、秘密のセルが見える');
  });

  it('（jade-rs）見出しの行の「password: 値」は伏せない（Electron 版の secrets.js は見出しの行を対象にしない）', async () => {
    for (const alwaysShowMarks of [false, true]) {
      await app.setPrefs({ alwaysShowMarks });
      await app.select(0);
      await app.waitFor((s) => s.doc.selection[1] === 0 && drawn(s).some((l) => l.includes('headingvalue')), {
        message: `見出しの値が見えません（alwaysShowMarks=${alwaysShowMarks}）`,
      });
    }
  });

  // 本文の位置 pos の字より左に描いた図形（四角・線）の数。リストの行の左の記号・コールアウトの札は図形で描く
  const shapesLeftOf = async (pos) => {
    const r = await app.area('share', 'range', { from: pos, to: pos + 1 });
    assert.ok(r, `位置 ${pos} の字が描かれていません`);
    const p = await app.painted({ x: 0, y: r.y + 2, w: Math.max(1, r.x - 1), h: Math.max(1, r.h - 4) });
    return p.quads.length + p.paths.length;
  };

  it('（jade-rs）記号を常に見せる設定で、伏せた値のあるリストの行・コールアウトの題の行は、伏せた値の無い同じ形の行と同じに描く（左の記号・種類の札を足さない）', async () => {
    // 行番号は切る（行の字を比べるので、行ごとに違う番号の字を入れない）
    await app.setPrefs({ alwaysShowMarks: true, lineNumbers: false });
    await app.select(0);
    await app.waitFor((s) => s.doc.selection[1] === 0 && drawn(s).some((l) => l.includes('ふつうの項目')), {
      message: '本文が描かれません',
    });
    await new Promise((r) => setTimeout(r, 300));
    // リスト: 「- token: …」と「- ふつうの項目」の、行の最初の字より左の図形の数が同じ
    const list = await shapesLeftOf(MEMO.indexOf('token'));
    const plainList = await shapesLeftOf(MEMO.indexOf('ふつうの項目'));
    // コールアウトの題: 「> [!NOTE] password: …」と「> [!NOTE] ふつうの題」の、題の最初の字より左の字と図形が同じ
    const rows = await paintedRows(app);
    const head = (needle) => {
      const row = rows.find((r) => r.includes(needle));
      return row ? row.slice(0, row.indexOf(needle)) : null;
    };
    const callout = await shapesLeftOf(MEMO.indexOf('password: callout'));
    const plainCallout = await shapesLeftOf(MEMO.indexOf('ふつうの題'));
    assert.deepEqual(
      // 空白は字として描かないので、描いた字の並びは「>[!NOTE]password:•••」。題の行が記号の字のまま描かれていれば、
      //   「[!NOTE]」の前は同じ（札を描いて記号を隠すと、「[!NOTE]password」が見つからない）
      { list, callout, calloutHead: head('[!NOTE]password') },
      { list: plainList, callout: plainCallout, calloutHead: head('[!NOTE]ふつう') },
    );
  });
});
