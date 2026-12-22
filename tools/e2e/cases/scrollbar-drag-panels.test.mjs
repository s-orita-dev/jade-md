// （jade-rs）本文のほかの、スクロールバーの出る欄も、つまみをつかんで少しずつ動かしたとき、つまみがマウスに付いてきて跳ばない（R216）。
//   ここの欄は、中身の本当の長さでつまみを決める（scrollbar.rs の Source::Handle）。本文・検索の結果・プレビューの小窓
//   （見積もりの一覧）は scrollbar-drag.test.mjs。測ったずれの最大は、環境変数 JADE_SB_REPORT のファイルに 1 行ずつ足す
import { appendFileSync } from 'node:fs';
import { describe, it, withApp, waitUntil } from '../lib.mjs';
import { barIn, hbarNamed, dragDownUp } from '../scrollbar.mjs';

const pad = (i) => String(i).padStart(3, '0');
// 一覧・Ctrl+P・補完・ホームに並べるメモ（300 件。行の高さが違うように、ステータスとタグを付けたものを交ぜる）
const STATUS = ['active', 'onhold', 'done', 'dropped'];
const MANY = Object.fromEntries(
  Array.from({ length: 300 }, (_, i) => [
    `ノート${i % 5}/メモ${pad(i)}.md`,
    (i % 3 === 0 ? `---\nstatus: ${STATUS[i % 4]}\ntags: [タグ${pad(i)}]\n---\n` : '') + `# メモ${pad(i)}\n\n本文 ${i}\n`,
  ]),
);
// 情報パネルの目次が長くなるメモ（見出し 200。長い見出しは折り返す）
const HEADS = '# 見出し\n\n' + Array.from({ length: 200 }, (_, i) => `## 見出し ${i}${i % 5 === 0 ? ' ' + '長い見出しの名前'.repeat(6) : ''}\n本文 ${i}\n`).join('\n');

async function measure(app, name, bar) {
  const r = await dragDownUp(app, bar);
  if (process.env.JADE_SB_REPORT) appendFileSync(process.env.JADE_SB_REPORT, `${JSON.stringify({ name, worst: +r.worst.toFixed(2), moved: r.moved.map((m) => +m.toFixed(1)) })}\n`);
}
const boxOf = async (app, id) => app.target(id);

describe('（jade-rs）本文のほかの欄のスクロールバーのつまみをつかんで動かす', () => {
  it('（jade-rs）サイドバーのメモの一覧（ツリー）・お気に入り・ステータス・タグの欄・Ctrl+P の一覧・補完の窓・情報パネル・ホーム', () =>
    withApp(
      {
        files: { ...MANY, '見出し.md': HEADS },
        uiState: { showPanel: true, favorites: Array.from({ length: 60 }, (_, i) => `vault/ノート${i % 5}/メモ${pad(i)}.md`) },
      },
      async (app) => {
        await app.waitFor((s) => s.ready);
        await measure(app, 'ホーム', await barIn(app, await boxOf(app, '#home')));
        await measure(app, 'メモの一覧（ツリー）', await barIn(app, await boxOf(app, '#memo-list')));
        await measure(app, 'お気に入り', await barIn(app, await boxOf(app, '#fav-list')));
        await measure(app, 'タグ', await barIn(app, await boxOf(app, '#tag-rows')));
        // ステータスの欄は 4 行なので、窓を低くして、欄を縮めてスクロールさせる（style.css 183 行の flex 0 1 auto）。
        //   高さ 500 では、2026-12-21 の形で 4 行が丸ごと収まり、縮まなかった（2026-12-22）
        await app.resize(1280, 400);
        await measure(app, 'ステータス', await barIn(app, await boxOf(app, '#status-body')));
        await app.resize(...app.viewport0);
        await app.key('Ctrl+P');
        await measure(app, 'Ctrl+P の一覧', await barIn(app, await boxOf(app, '#quick-list')));
        await app.key('Escape');
        await app.quickOpen('見出し');
        await measure(app, '情報パネル', await barIn(app, await boxOf(app, '#side-panel')));
        // 補完の窓は、リンク・タグ・見出しの候補が 8 件までで収まる。スクロールするのは、書式の一覧（/ の 60 件まで。assist.rs）
        await app.select(HEADS.length - 1);
        await app.type('\n/');
        // バーは、窓の中の一覧（#complete-list）より上から始まるので、上へ広げて探す
        const c = await app.target('#complete-list');
        await measure(app, '補完の窓（/ の書式の一覧）', await barIn(app, { ...c, y: c.y - 40, h: c.h + 40 }));
      },
    ));
});

// 名前を付けた所（s.targets。[左, 上, 幅, 高さ]）が、欄 scroller の見える所に入るまで、欄をホイールで送る
async function revealIn(app, name, scroller) {
  for (let i = 0; i < 40; i++) {
    const t = (await app.state()).targets[name];
    const b = await app.target(scroller);
    if (t && t[1] >= b.y && t[1] + t[3] <= b.y + b.h) return;
    await app.scroll(scroller, t && t[1] < b.y ? -80 : 80);
  }
}

describe('（jade-rs）画面・ダイアログ・メニューのスクロールバーのつまみをつかんで動かす', () => {
  it('（jade-rs）設定画面の本文と、選択欄の一覧', () =>
    withApp({ files: { 'a.md': '# a\n' } }, async (app) => {
      await app.key('Ctrl+,');
      await app.waitFor((s) => s.settings, { message: '設定画面が開きません' });
      await measure(app, '設定画面', await barIn(app, await app.target('#set-body')));
      await app.click('#set-page-1');
      await app.waitFor((s) => s.settings === '本文', { message: '本文のページになりません' });
      const s = await app.waitFor((s) => Object.keys(s.targets).some((k) => k.startsWith('select:docFontLatin:')), { message: '英字のフォントの選択欄がありません' });
      const name = Object.keys(s.targets).find((k) => k.startsWith('select:docFontLatin:'));
      await revealIn(app, name, '#set-body');
      await app.click(name);
      await app.target('#set-select-list');
      await measure(app, '設定の選択欄の一覧', await barIn(app, await app.target('#set-select-list')));
    }));

  it('（jade-rs）変数の画面の本文と見本', () => {
    // 変数の欄が 30 行・見本が 40 行のコードブロック（コピーのボタンで変数の画面を開く）
    const lines = Array.from({ length: 40 }, (_, i) => `echo {{v${i % 30}}} 行${i}`).join('\n');
    return withApp({ files: { 'a.md': '# a\n\n```sh\n' + lines + '\n```\n' } }, async (app) => {
      await app.quickOpen('a');
      const copy = (await app.elements('code-copy')).find((e) => e.visible);
      await app.click(`#${copy.id}`);
      await app.target('#vars-dialog');
      await measure(app, '変数の画面の本文', await barIn(app, await app.target('#vars-scroll')));
      // 見本は箱の下の方（窓の外）にあるので、箱の本文を末尾まで送ってから測る
      await app.scroll('#vars-scroll', 100_000);
      await measure(app, '変数の画面の見本', await barIn(app, await app.target('#vars-preview')));
    });
  });

  it('（jade-rs）タグの名前を変える画面の、書き換えるメモの一覧', () => {
    const files = Object.fromEntries(Array.from({ length: 40 }, (_, i) => [`札${pad(i)}.md`, `---\ntags: [共通]\n---\n# 札${pad(i)}\n`]));
    return withApp({ files }, async (app) => {
      await app.waitFor((s) => s.ready);
      await app.area('tagrename', 'open', { tag: '共通' });
      await app.target('#tr-list');
      await measure(app, 'タグの名前を変える画面の一覧', await barIn(app, await app.target('#tr-list')));
    });
  });

  it('（jade-rs）一覧の右クリックの下の段（ファイルを移動）', () => {
    // 移動先のフォルダが 60 個（下の段が窓に収まらない）
    const files = { 'メモ.md': '# メモ\n' };
    for (let i = 0; i < 60; i++) files[`棚${pad(i)}/置き.md`] = `# 置き${i}\n`;
    return withApp({ files }, async (app) => {
      await app.waitFor((s) => s.ready);
      await app.area('motion', 'memo_menu', { title: 'メモ', x: 100, y: 100 });
      const item = await app.target('menu:ファイルを移動');
      await app.hover(item.x + item.w / 2, item.y + item.h / 2);
      await waitUntil(async () => (await app.bounds('#ctx-sub'))?.visible, { message: '下の段が出ない' });
      await measure(app, '一覧の右クリックの下の段', await barIn(app, await app.target('#ctx-sub')));
    });
  });

  it('（jade-rs）本文の右クリックの下の段（コードの言語）', () =>
    withApp({ files: { 'メモ.md': '# メモ\n\n```js\nconst a = 1;\n```\n' } }, async (app) => {
      await app.quickOpen('メモ');
      const p = await app.charCenter('# メモ\n\n```js\nconst'.length);
      await app.clickAt(p.x, p.y, { button: 'right' });
      const s = await app.waitFor((s) => s.editing?.menu?.some((m) => m.startsWith('言語')), { message: '本文の右クリックに言語がありません' });
      const i = s.editing.menu.findIndex((m) => m.startsWith('言語'));
      const lang = await app.target(`#ctx-item-0-${i}`);
      await app.hover(lang.x + lang.w / 2, lang.y + lang.h / 2);
      await waitUntil(async () => (await app.bounds('#ctx-list-1'))?.visible, { message: '言語の下の段が出ない' });
      await measure(app, '本文の右クリックの下の段（言語）', await barIn(app, await app.target('#ctx-list-1')));
    }));

  it('（jade-rs）履歴の画面の版の一覧と、違いの欄', () =>
    withApp({ files: { '版.md': '# 版\n\n0\n' } }, async (app) => {
      await app.quickOpen('版');
      for (let n = 1; n <= 30; n++) {
        await app.setDoc(`# 版\n\n${Array.from({ length: 60 }, (_, k) => `版${n} の行 ${k}`).join('\n')}\n`, 0);
        await app.key('Ctrl+S');
        await app.waitFor((s) => s.doc && !s.doc.dirty, { message: `版 ${n} の保存が済まない` });
      }
      await app.command('このメモの履歴');
      await app.waitFor((s) => s.modal === 'history' && s.files.history >= 20, { message: '履歴に版が並ばない' });
      await measure(app, '履歴の版の一覧', await barIn(app, await app.target('#hist-list')));
      await measure(app, '履歴の違いの欄', await barIn(app, await app.target('#hist-diff')));
    }));

  it('（jade-rs）取り込みの画面のファイルの一覧と、違いの欄', () =>
    withApp({ files: { '棚/重なり.md': `# 重なり\n\n${Array.from({ length: 60 }, (_, k) => `手元の行 ${k}`).join('\n')}\n` } }, async (app) => {
      await app.waitFor((s) => s.ready);
      const paths = [];
      app.write('../取込元/重なり.md', `# 重なり\n\n${Array.from({ length: 60 }, (_, k) => `取込の行 ${k}`).join('\n')}\n`);
      paths.push(app.path('../取込元/重なり.md'));
      for (let i = 0; i < 40; i++) {
        app.write(`../取込元/持ち込み${pad(i)}.md`, `# 持ち込み${i}\n`);
        paths.push(app.path(`../取込元/持ち込み${pad(i)}.md`));
      }
      await app.pick(paths);
      await app.rightClick('row:dir:vault/棚');
      await app.click('menu:ここにファイルを取込');
      await app.waitFor((s) => s.modal === 'import', { message: '取り込みの画面が出ない' });
      await measure(app, '取り込みのファイルの一覧', await barIn(app, await app.target('#imp-list')));
      // 違いの欄は、手元に同じ名前のメモがあるファイル（先頭の行）を選ぶと出る
      await app.click('#imp-row-0');
      await measure(app, '取り込みの違いの欄', await barIn(app, await app.target('#imp-diff')));
    }));

  it('（jade-rs）折り返さない本文の下の横のバー', () =>
    withApp({ files: { '横.md': `# 横\n\n${'abcdefghij '.repeat(60)}\n` }, prefs: { lineWrap: false } }, async (app) => {
      await app.quickOpen('横');
      await app.target('#body-hbar');
      await measure(app, '本文の横のバー', await hbarNamed(app, '#body-hbar', '#body-hbar-thumb'));
    }));

  // 表の下のバーは、カーソルのある、はみ出す表だけに出る（table_scroll.rs）
  it('（jade-rs）表の下の横のバー', () => {
    const cols = Array.from({ length: 30 }, (_, i) => `列${i + 1}`);
    const doc = `# 表\n\n| ${cols.join(' | ')} |\n|${cols.map(() => '---').join('|')}|\n| ${cols.map((c) => c + 'の値').join(' | ')} |\n`;
    return withApp({ files: { '表.md': doc } }, async (app) => {
      await app.quickOpen('表');
      await app.select(doc.indexOf('列1') + 1);
      const bar = await waitUntil(async () => (await app.elements('table-hbar')).find((e) => e.visible && /^table-hbar-\d+$/.test(e.id)), { message: '表の下のバーが出ない' });
      await measure(app, '表の下のバー', await hbarNamed(app, `#${bar.id}`, `#${bar.id.replace('table-hbar', 'table-hbar-thumb')}`));
    });
  });
});
