// （jade-rs）設定を既定から変えても、画面の形が崩れない（2026-12-02。折り返しをオフにしたヘルプで、コールアウトの題が 1 字ずつ
//   縦に並ぶ崩れを、ユーザーが手で見つけた。既定の設定でしか形を見ていなかった）。
//   画面の形・寸法・表示に効く設定（pref_items.rs の ITEMS とテーマ・形）を 1 つずつ既定の逆・下限・上限・全部の値にして、代表の画面と
//   2 つの窓の幅で、崩れの印（layout.mjs）を取る。既定の設定の同じ画面・同じ幅の印に無い印が出たら落とす。
//   ふだん（関門 ②）は窓の幅 760 だけ・設定の数を絞って回す。JADE_LAYOUT_FULL=1 で、2 つの幅・全部の設定を回す。
//   折り返し（pageFit）は、本文の崩れを別の会話（polish-body）が直しているので、この表に入れない
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { App, describe, it, X } from '../lib.mjs';
import { BY_DESIGN, layoutDiff, layoutMarks } from '../layout.mjs';
import { encodeRgbaPng } from '../../bench-image-lib.mjs';

const FULL = process.env.JADE_LAYOUT_FULL === '1';
const HEIGHT = 800;
const WIDTHS = FULL ? [1400, 760] : [760];

// 作り物の本文（見出し・表・コード・コールアウト・図・引用・リスト・長い行）
const LONG = 'とても長い行です。'.repeat(24);
const DOC = [
  '# 見本の見出し',
  '',
  '## 二つ目の見出し',
  '',
  '> [!note] コールアウトの題は少し長めの言葉',
  '> コールアウトの中の文です。',
  '',
  '| 名前 | 値 | 説明の列 |',
  '|---|---|---|',
  '| りんご | 3 | 赤い果物 |',
  '| みかん | 12 | 冬の果物で長めの説明 |',
  '',
  '```js',
  'const answer = 42; // コードの行のコメント',
  '```',
  '',
  '```mermaid',
  'graph LR',
  '  A[始め] --> B[終わり]',
  '```',
  '',
  '> 引用の文です。',
  '',
  '- リストの一つ目',
  '  - 入れ子の項目',
  '- [ ] やること',
  '',
  LONG,
  '',
].join('\n');
const FILES = { '見本.md': DOC, 'もう一つ.md': '# もう一つ\n\n見本の言葉を含む文\n', 'フォルダ/中のメモ.md': '# 中のメモ\n\n見本\n' };

// 変える設定（名前, 値）。チェックは既定の逆、数は下限と上限、選ぶ物は全部の値
const VARIANTS_FULL = [
  ['画面の文字 12', { uiSize: 12 }],
  ['画面の文字 17', { uiSize: 17 }],
  ['本文の文字 12', { docSize: 12 }],
  ['本文の文字 22', { docSize: 22 }],
  ['タイトルの文字 18', { titleSize: 18 }],
  ['タイトルの文字 40', { titleSize: 40 }],
  ['行間 1.2', { lineHeight: 1.2 }],
  ['行間 2.6', { lineHeight: 2.6 }],
  ['本文の幅 600', { pageWidth: 600 }],
  ['本文の幅 1600', { pageWidth: 1600 }],
  ['折り返し オフ', { lineWrap: false }],
  ['折り返し オフ・本文の領域 オフ・行番号', { lineWrap: false, pageFit: false, lineNumbers: true }],
  ['行番号', { lineNumbers: true }],
  ['記号を常に表示', { alwaysShowMarks: true }],
  ['今の行の強調', { activeLine: true }],
  ['ステータスバー', { statusBar: true }],
  ['書式のバー', { formatBar: true }],
  ['フルパス', { sidePath: true }],
  ['フォント 明朝', { uiFont: 'yu-mincho', docFont: 'yu-mincho' }],
  ['テーマ light', { theme: 'light' }],
  ['テーマ solarized-osaka', { theme: 'solarized-osaka' }],
  ['テーマ solarized-okinawa', { theme: 'solarized-okinawa' }],
  ['テーマ 帳面', { theme: 'ledger' }],
  ['形 ブロック', { shape: 'block' }],
  // 効き合いそうな組
  ['画面の文字 17・ステータスバー・書式のバー', { uiSize: 17, statusBar: true, formatBar: true }],
  ['本文の文字 22・行番号・記号', { docSize: 22, lineNumbers: true, alwaysShowMarks: true }],
  ['帳面・画面の文字 17', { theme: 'ledger', uiSize: 17 }],
  ['ブロック・画面の文字 17', { shape: 'block', uiSize: 17 }],
];
// ふだん回す分（形の寸法に効く物の両端と、効き合いの組）
const QUICK = new Set(['折り返し オフ', '折り返し オフ・本文の領域 オフ・行番号', '画面の文字 17', '本文の文字 22', 'タイトルの文字 40', '行間 2.6', '本文の幅 600', '行番号', 'ステータスバー', '書式のバー', 'テーマ 帳面', '形 ブロック', '画面の文字 17・ステータスバー・書式のバー', '帳面・画面の文字 17']);
const VARIANTS = FULL ? VARIANTS_FULL : VARIANTS_FULL.filter(([n]) => QUICK.has(n));

// 画面（名前, 出す, 片付ける）。ホームは、何も開いていない起動の直後
const SCREENS = [
  ['ホーム', async () => {}, async () => {}],
  ['メモ', async (app) => app.openMemo('見本'), async () => {}],
  ['分割', async (app) => { await app.openMemo('見本'); await app.key('Ctrl+\\'); }, async (app) => app.command('分割を閉じる')],
  ['Ctrl+F の帯', async (app) => { await app.openMemo('見本'); await app.key('Ctrl+F'); await app.type('見本'); }, async (app) => app.key('Escape')],
  ['Ctrl+P', async (app) => { await app.key('Ctrl+P'); await app.type('見本'); }, async (app) => app.key('Escape')],
  ['検索の結果', async (app) => { await app.click('#search-field'); await app.type('見本'); }, async (app) => { await app.key('Ctrl+A'); await app.key('Backspace'); await app.key('Escape'); }],
  ['設定画面', async (app) => app.key('Ctrl+,'), async (app) => app.key('Escape')],
  ['ヘルプ', async (app) => app.key('F1'), async (app) => app.key('Ctrl+W')],
];

// 今わかっていて、直していない崩れ（印の key・出る画面と設定 when・訳）。ここに無い崩れが出たら落ちる。印の key だけで許すと、
//   同じ崩れが別の設定で出ても隠れるので、出た画面と設定に限る（折り返しをオフにしたときの崩れが、行番号の既知に隠れた）
const KNOWN = [
  // 行番号を出すと、ヘルプのコールアウトの題（「まずはここから」）が 1 字ずつ縦に並ぶ。題の箱（render.rs の callout_head）が、
  //   行番号の行の中で中身の最小の幅まで縮む（推測）。折り返しをオフにしたときの同じ崩れを、polish-body が直している
  { key: '縦に並ぶ:まずはここから', when: (screen, patch) => screen === 'ヘルプ' && patch.lineNumbers === true, why: '行番号でヘルプのコールアウトの題が縦に並ぶ（polish-body の直しと同じ所）' },
  // 窓の幅 760 では、Ctrl+F の帯（幅の決まった入力欄 220px。style.css 846 行）が本文の区画より広く、左のサイドバーへ出る。
  //   縮めるか、区画で切るかの判断が要る（今わかっている崩れ）
  ...['はみ出し:pane-l>find-input', 'はみ出し:pane-l>find-toggle-replace'].map((key) => ({ key, when: (screen, patch, w) => screen === 'Ctrl+F の帯' && w === 760 && !patch, why: '狭い幅で Ctrl+F の帯が区画の左へ出る' })),
];
// 既知の崩れか（patch は既定の設定なら null）
const known = (m, screen, patch, w) => KNOWN.some((k) => k.key === m.key && k.when(screen, patch, w));

const OUT = join(tmpdir(), 'jade-prefs-layout');
const settle = async (app) => {
  await app.send('frame');
  await new Promise((r) => setTimeout(r, 150));
  await app.send('frame');
};
async function marksOf(app, w) {
  await settle(app);
  const els = await app.elements('');
  const p = await app.painted({ x: 0, y: 0, w: 4000, h: 4000 });
  return layoutMarks(els, p.glyphs, [w, HEIGHT]);
}
async function shoot(app, w, name) {
  try {
    mkdirSync(OUT, { recursive: true });
    const p = await app.pixels({ x: 0, y: 0, w, h: HEIGHT });
    const file = join(OUT, `${name.replace(/[^\p{L}\p{N}.+-]+/gu, '_')}.png`);
    writeFileSync(file, encodeRgbaPng(p.w, p.h, p.data));
    return file;
  } catch (e) {
    return `（撮れない: ${e.message}）`;
  }
}
// 既定の設定の画面に出た印の key（幅をまたいで集める）。許しの表（BY_DESIGN）の行のうち、どの画面にも出ない行を落とす
//   （アプリバーを無くした後も、前の形の行（titlebar>quick-results・rail|set-body）が残っていた。理由の無くなった行が、別の崩れを
//   黙って許さないように）。幅 1400 だけで出る行（Ctrl+F の「置換」の矢印と題の欄。760 では帯が区画の左へ出て題に重ならない）が
//   あるので、両方の幅を回す JADE_LAYOUT_FULL=1 のときだけ、最後の幅（760）の後で見る
const seenBase = new Set();
const ranWidths = new Set();
const nulls = (patch) => Object.fromEntries(Object.keys(patch).map((k) => [k, null]));

describe('（jade-rs）設定を既定から変えても、画面の形が崩れない', () => {
  for (const w of WIDTHS) {
    it(`（jade-rs）窓の幅 ${w}: ${VARIANTS.length} 通りの設定 × ${SCREENS.length} 画面で、既定の設定に無い崩れが出ない`, async () => {
      const found = [];
      const bases = [];
      for (const [screen, show, hide] of SCREENS) {
        const app = await App.launch({ files: FILES });
        try {
          await app.resize(w, HEIGHT);
          await show(app);
          const base = await marksOf(app, w);
          for (const m of base) seenBase.add(m.key);
          bases.push(...base.map((m) => `${screen}: ${m.kind}: ${m.detail}`));
          // 既定の設定の画面も、わざとの作り（BY_DESIGN）と既知の崩れのほかに、印を出さない
          const odd = base.filter((m) => !BY_DESIGN.has(m.key) && !known(m, screen, null, w));
          if (odd.length) found.push({ w, screen, name: '既定の設定', diff: odd, shot: await shoot(app, w, `${w}_${screen}_既定`) });
          for (const [name, patch] of VARIANTS) {
            await app.area('core', 'set_prefs', { prefs: patch });
            const diff = layoutDiff(base, await marksOf(app, w)).filter((m) => !known(m, screen, patch, w));
            if (diff.length) found.push({ w, screen, name, diff, shot: await shoot(app, w, `${w}_${screen}_${name}`) });
            await app.area('core', 'set_prefs', { prefs: nulls(patch) });
          }
          await hide(app);
        } finally {
          app.kill();
        }
      }
      mkdirSync(OUT, { recursive: true });
      writeFileSync(join(OUT, `base-${w}.txt`), bases.join('\n'));
      ranWidths.add(w);
      if (FULL && WIDTHS.every((x) => ranWidths.has(x))) {
        const stale = [...BY_DESIGN.keys()].filter((k) => !seenBase.has(k));
        if (stale.length) found.push({ w, screen: '全部の画面', name: '既定の設定', diff: stale.map((k) => ({ kind: '許しの表の古い行', detail: `${k}（${BY_DESIGN.get(k)}）がどの画面にも出ない。layout.mjs の BY_DESIGN から消す` })), shot: '（撮らない）' });
      }
      const text = found.map((f) => `- 幅 ${f.w}・${f.screen}・${f.name}（${f.shot}）\n${f.diff.map((m) => `    ${m.kind}: ${m.detail}`).join('\n')}`).join('\n');
      if (found.length) {
        mkdirSync(OUT, { recursive: true });
        writeFileSync(join(OUT, `report-${w}.txt`), text);
      }
      assert.equal(found.length === 0, X(true, false), `既定の設定に無い崩れが ${found.length} 組:\n${text}`);
    });
  }
});
