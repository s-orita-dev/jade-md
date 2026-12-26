// （jade-rs）英語の画面（docs/i18n.md）。設定の言語で English を選んだとき（訳し終えるまでは、Windows の表示言語が英語でも日本語のまま）、
//   訳した画面について、(a) 英語の文が出る (b) かな・漢字が出ない（メモの中身は英語の作り物にして、出たら画面の文と分かるようにする）
//   (c) 日本語の画面に無い崩れ（窓の外・はみ出し・重なり・字の切れ・縦に並ぶ。layout.mjs）が出ない、を見る。
//   画面を訳したら SCREENS に 1 行足す（見る所 region・出し方 show・出るはずの英語 expect）
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { App, describe, it, X } from '../lib.mjs';
import { BY_DESIGN, layoutDiff, layoutMarks } from '../layout.mjs';

// かな・漢字と、日本語の文の記号（数の欄の「＋」のような、記号だけのボタンは数えない）
// 全角の空白（U+3000）も日本語の字として数える（英語の画面で、項目の名前とキーの間に全角の空白が出ていた。段 B のレビュー）
const JA = /[\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Han}「」『』（）【】、。・：！？ー\u3000]+/gu;
// 英語の画面でもそのまま出す日本語（tools/i18n/keep-ja.tsv のうち、ここで見る画面に出る物）
const ALLOWED = ['日本語'];
const FILES = {
  'Shopping list.md': '# Shopping list\n\n- milk\n- eggs\n',
  'Projects/Plan.md': '# Plan\n\nSome text.\n',
  // ステータスの札（jade-core の Status。画面に出す名前は display）
  'Status note.md': '---\nstatus: active\n---\n# Status note\n\nIn progress.\n',
  // メモ以外のファイル（ファイルの右クリックのメニュー。一覧に出すため、設定の treeExts に xlsx を入れて起動する）
  'Budget.xlsx': 'dummy',
  // 表の右クリックのメニュー（editor/table_ops.rs）
  'Table.md': '# Table\n\n| Item | Count |\n|---|---|\n| milk | 2 |\n',
  // 吹き出し（callout.rs。> [!TIP] の見出し）
  'Callout.md': '# Callout\n\nSome text.\n\n> [!TIP]\n> Remember this.\n',
};
const W = 1280;
const H = 800;

// 設定画面のページ（#set-page-N。Page::ALL の並び）と、出るはずの英語
const PAGES = [
  ['Appearance', ['Language', 'English', 'Theme']],
  ['Editor', ['Line numbers']],
  ['Notes & tabs', ['New note']],
  ['List', []],
  ['Window', []],
  ['About', []],
];
const settle = async (app) => {
  await app.send('frame');
  await app.send('frame');
};
const menuShown = (app) => app.waitFor((s) => Object.keys(s.targets).some((k) => k.startsWith('menu:')), { message: '右クリックのメニューが出ません' });
// 右クリックのメニューの項目に乗せて、下の段を出す（項目の名前は、言語ごとの表示の名前）
const openSub = async (app, label) => {
  const item = await app.target(`menu:${label}`);
  await app.hover(item.x + item.w / 2, item.y + item.h / 2);
  await app.target('#ctx-sub');
};
const JA_LABEL = { Status: 'ステータス', 'Export note': 'このメモを出力' };
// 「Shopping list」の本文の「milk」の真ん中を右クリックする（本文の右クリックのメニュー。editor/context_menu.rs）。
//   本文のメニューの箱は ctx-list-{段}、項目は ctx-item-{段}-{番}（menu: の名前は付けない）。
//   選んでいない・リンクでない所の項目は「段落の形式」「挿入」・区切り・「貼り付け」の順
const bodyMenu = async (app) => {
  await app.openMemo('Shopping list');
  await settle(app);
  const at = await app.charCenter(FILES['Shopping list.md'].indexOf('milk') + 1);
  assert.ok(at, '本文の「milk」が描かれていません（前提）');
  await app.clickAt(at.x, at.y, { button: 'right' });
  await app.target('#ctx-list-0');
};
// 「milk」をダブルクリックで選んでから、その上を右クリックする（選んだときだけ出る書式の項目。context_menu.rs）
const bodyMenuSelected = async (app) => {
  await app.openMemo('Shopping list');
  await settle(app);
  const at = await app.charCenter(FILES['Shopping list.md'].indexOf('milk') + 1);
  assert.ok(at, '本文の「milk」が描かれていません（前提）');
  await app.clickAt(at.x, at.y, { clicks: 2 });
  await app.waitFor((s) => s.doc && s.doc.selection[0] !== s.doc.selection[1], { message: '「milk」を選べません（前提）' });
  await app.clickAt(at.x, at.y, { button: 'right' });
  await app.target('#ctx-list-0');
};
// 本文のメニューの i 番目の項目に乗せて、下の段を出す
const bodySub = async (app, i) => {
  const item = await app.target(`#ctx-item-0-${i}`);
  await app.hover(item.x + item.w / 2, item.y + item.h / 2);
  await app.target('#ctx-list-1');
};
// 言語の分からない手順の中で、表示の名前を選ぶ（日本語の画面でも同じ手順で出して、崩れを比べるため）
const labelOf = async (app, en) => ((await app.shown(`menu:${en}`)) ? en : JA_LABEL[en]);

// 画面（名前, 見る所の要素の id, 出し方, 片付け方, 出るはずの英語）。en は英語の画面か（日本語の画面でも同じ手順で出し、崩れを比べる）
const SCREENS = [
  // 起動した直後のホーム（メモを開く前）
  {
    name: 'ホーム',
    region: /^home$/,
    show: async (app) => {
      await app.target('#home');
    },
    hide: async () => {},
    expect: ['New note', 'Find a note', 'Help', 'Recently updated'],
  },
  ...PAGES.map(([page, words], i) => ({
    name: `設定: ${page}`,
    region: /^set-(page-\d+|body|close)$/,
    show: async (app) => {
      await app.key('Ctrl+,');
      await app.click(`#set-page-${i}`);
    },
    hide: (app) => app.key('Escape'),
    // ページは縦に長いので、本文の欄を下までスクロールしながら見る
    scroll: '#set-body',
    expect: [page, ...words],
  })),
  {
    name: 'コマンドパレット',
    region: /^(quick-input|quick-results|cmd-title|cmd-kind)$/,
    show: async (app) => {
      await app.key('Ctrl+Shift+P');
      await app.waitFor((s) => s.focus === 'quick', { message: 'コマンドパレットが開く' });
    },
    hide: (app) => app.key('Escape'),
    // 枠の線の上の名前の札（Commands）は、2026-12-21 に形を角丸の 1 つにして無くした
    expect: ['New folder', 'Toggle sidebar'],
  },
  {
    name: 'Ctrl+P',
    region: /^(quick-input|quick-results|cmd-title|cmd-kind)$/,
    show: async (app) => {
      await app.key('Ctrl+P');
      await app.waitFor((s) => s.focus === 'quick', { message: 'Ctrl+P の欄が開く' });
    },
    hide: (app) => app.key('Escape'),
    expect: ['“@” Headings in this note', 'Shopping list'],
  },
  {
    name: 'メモの右クリック',
    region: /^(ctxmenu|ctx-sub)$/,
    show: async (app) => {
      await app.rightClick('row:memo:vault/Shopping list.md');
      await menuShown(app);
    },
    hide: (app) => app.key('Escape'),
    expect: ['Open', 'Rename…', 'Status', 'Delete note'],
  },
  {
    name: 'タブの右クリック',
    region: /^(ctxmenu|ctx-sub)$/,
    show: async (app) => {
      await app.openMemo('Shopping list');
      await app.rightClick('#tab-l-0');
      await menuShown(app);
    },
    hide: (app) => app.key('Escape'),
    expect: ['New note', 'Pin tab', 'Close tab'],
  },
  {
    name: 'ステータスの札',
    region: /^status-chip$/,
    show: async (app) => {
      await app.openMemo('Status note');
    },
    hide: async () => {},
    expect: ['Active'],
  },
  {
    name: 'サイドバー',
    region: /^sidebar$/,
    show: async () => {},
    hide: async () => {},
    // お気に入りの欄は、お気に入りがあるときだけ出る
    expect: ['Search', 'New note', 'Status', 'Active', 'Tags', 'Folders'],
  },
  {
    name: 'タブの帯と状態の帯',
    region: /^(tab-strip-l|e-status)$/,
    show: async () => {},
    hide: async () => {},
    // 開いたままの保存の状態（保存済み）は、形によっては出さない（文字数・行数は出す）
    expect: ['Status note', '25 characters', '4 lines'],
  },
  {
    name: '情報パネル',
    region: /^side-panel$/,
    show: async (app) => {
      await app.key('Ctrl+Shift+O');
      await app.target('#side-panel');
    },
    hide: (app) => app.key('Ctrl+Shift+O'),
    expect: ['Outline', 'Backlinks', 'Tags'],
  },
  {
    name: 'メモの右クリックのステータスの下の段',
    region: /^(ctxmenu|ctx-sub)$/,
    show: async (app) => {
      await app.rightClick('row:memo:vault/Shopping list.md');
      await menuShown(app);
      await openSub(app, await labelOf(app, 'Status'));
    },
    hide: (app) => app.key('Escape'),
    expect: ['Active', 'On hold', 'Done', 'Dropped', 'None'],
  },
  {
    name: 'メモの右クリックの出力の下の段',
    region: /^(ctxmenu|ctx-sub)$/,
    show: async (app) => {
      await app.rightClick('row:memo:vault/Shopping list.md');
      await menuShown(app);
      await openSub(app, await labelOf(app, 'Export note'));
    },
    hide: (app) => app.key('Escape'),
    expect: ['Export note', 'HTML (embed images)'],
  },
  {
    name: 'ペインの右クリック（pane_entries）',
    region: /^(ctxmenu|ctx-sub)$/,
    show: async (app) => {
      // タブの帯の右の端の空き所
      const b = await app.target('#tab-strip-l');
      await app.clickAt(b.x + b.w - 8, b.y + b.h / 2, { button: 'right' });
      await menuShown(app);
    },
    hide: (app) => app.key('Escape'),
    expect: ['New note'],
  },
  {
    name: 'ファイルの右クリック（file_entries）',
    region: /^(ctxmenu|ctx-sub)$/,
    show: async (app) => {
      await app.rightClick('row:file:vault/Budget.xlsx');
      await menuShown(app);
    },
    hide: (app) => app.key('Escape'),
    expect: ['Open with default app', 'Copy path'],
  },
  // ここから段 B（editor）
  {
    name: 'メモ内の検索と置換',
    region: /^(find-|replace-)/,
    show: async (app) => {
      await app.openMemo('Shopping list');
      await app.key('Ctrl+H');
      await app.target('#replace-input');
      // 一致の無い語で、件数の欄に「0件」の訳を出す
      await app.type('zzz');
    },
    hide: (app) => app.key('Escape'),
    expect: ['No results', 'Replace with', 'Replace', 'Replace all'],
  },
  {
    name: '/ の一覧（slash.rs）',
    region: /^complete-list$/,
    show: async (app) => {
      await app.openMemo('Shopping list');
      await app.select(FILES['Shopping list.md'].length);
      await app.type('/');
      await app.target('#complete-list');
    },
    hide: async (app) => {
      await app.key('Escape');
      await app.key('Ctrl+Z');
    },
    expect: ['Bold', 'Italic', 'Strikethrough', 'Inline code'],
  },
  {
    name: '本文の右クリック',
    region: /^ctx-list-\d+$/,
    show: bodyMenu,
    hide: (app) => app.key('Escape'),
    expect: ['Paragraph style', 'Insert', 'Paste'],
  },
  {
    name: '本文の右クリック（字を選んだとき）',
    region: /^ctx-list-\d+$/,
    show: bodyMenuSelected,
    // 1 回目の Esc はメニューだけを閉じ、2 回目で選択が解ける。選択を残すと、次の画面のメニューが字を選んだときの並びになる
    hide: (app) => app.key('Escape', 2),
    expect: ['Bold', 'Italic', 'Ctrl+B', 'Copy'],
  },
  {
    name: '本文の右クリックの段落の形式の下の段',
    region: /^ctx-list-\d+$/,
    show: async (app) => {
      await bodyMenu(app);
      await bodySub(app, 0);
    },
    hide: (app) => app.key('Escape'),
    expect: ['Heading 1', 'Normal text', 'Bulleted list', 'Numbered list', 'Checklist'],
  },
  {
    name: '本文の右クリックの挿入の下の段',
    region: /^ctx-list-\d+$/,
    show: async (app) => {
      await bodyMenu(app);
      await bodySub(app, 1);
    },
    hide: (app) => app.key('Escape'),
    expect: ['Table', 'Horizontal rule', "Today's date", 'Link to note'],
  },
  {
    name: '表の右クリック（table_ops.rs）',
    region: /^table-menu/,
    show: async (app) => {
      await app.openMemo('Table');
      await settle(app);
      // 値の行（「milk」のセル）を右クリックする（table-menu-stale.test.mjs と同じ出し方）
      const cells = (await app.state()).editing.cells;
      const lines = Object.keys(cells).map((k) => Number(k.split(':')[0]));
      const c = cells[`${Math.max(...lines)}:0`];
      await app.clickAt(c[0] + c[2] / 2, c[1] + c[3] / 2, { button: 'right' });
      await app.target('#table-menu-0');
    },
    hide: (app) => app.key('Escape'),
    expect: ['Insert row above', 'Delete row', 'Column alignment: left', 'Format table'],
  },
  {
    name: 'ヘルプのタブの名前',
    region: /^tab-strip-l$/,
    show: async (app) => {
      await app.key('F1');
      await settle(app);
    },
    hide: (app) => app.key('Ctrl+W'),
    expect: ['Help'],
  },
  // ここから段 C（src の直下・jade-core）
  {
    name: '吹き出しの見出し（callout.rs）',
    region: /^callout-label$/,
    show: async (app) => {
      await app.openMemo('Callout');
      await settle(app);
      await app.target('#callout-label');
    },
    hide: async () => {},
    expect: ['Tip'],
  },
  {
    name: 'たたんだ「…」（more_entries）',
    region: /^(ctxmenu|ctx-sub)$/,
    show: async (app) => {
      // 帯が狭いと、＋・鍵・分割を「…」にたたむ（topbar.test.mjs と同じ出し方: 分割して右のペインを操作中にし、760px に狭める。
      //   サイドバーは先に畳むので、トグルで描かせる）。最後の画面なので、片付けは窓の大きさだけ戻す
      await app.key('Ctrl+\\');
      await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
      // 分割した右のペインは空で、操作中になる。メモを開いてタブを 1 枚置く
      await app.waitFor((s) => !s.active_left, { message: '右のペインが操作中にならない（前提）' });
      await app.openMemo('Shopping list');
      await app.target('#tab-r-0');
      await app.resize(760, H);
      await settle(app);
      if (!(await app.state()).sidebar.drawn) await app.key('Ctrl+Shift+B');
      await settle(app);
      await app.click('#tab-more-0');
      await menuShown(app);
    },
    hide: async (app) => {
      await app.key('Escape');
      await app.resize(W, H);
    },
    expect: ['New note', 'Make read-only'],
  },
];

const inside = (b, v) => b[0] <= v[0] + 1 && b[1] <= v[1] + 1 && b[0] + b[2] >= v[0] + v[2] - 1 && b[1] + b[3] >= v[1] + v[3] - 1;
const centerIn = (g, v) => {
  const cx = g.bounds[0] + g.bounds[2] / 2;
  const cy = g.bounds[1] + g.bounds[3] / 2;
  return cx >= v[0] && cx < v[0] + v[2] && cy >= v[1] && cy < v[1] + v[3];
};

// 見る所（region に合う要素）の中に見えている字。painted は枠に掛かる字を全部返すので、後ろの画面（ホーム・一覧）の字も入る。
//   要素ごとに、要素をまるごと覆う不透明の四角のうち、いちばん上の物より後に描いた字だけを取る（searchlist.mjs の findProblems と同じ）
async function glyphsOf(app, region) {
  const els = (await app.elements('')).filter((e) => e.visible && e.visible[2] > 0.5 && e.visible[3] > 0.5 && region.test(e.id));
  assert.ok(els.length, `見る所（${region}）の要素が画面にありません`);
  const p = await app.painted({ x: 0, y: 0, w: 4000, h: 4000 });
  const out = new Set();
  for (const e of els) {
    const floor = Math.max(-1, ...p.quads.filter((q) => q.background?.endsWith('ff') && inside(q.bounds, e.visible)).map((q) => q.order));
    for (const g of p.glyphs) if (g.font?.text && g.visible && g.order > floor && centerIn(g, e.visible)) out.add(g);
  }
  return [...out];
}

// 字を、画面の行ごと（上から）・行の中は左から並べた文にする。字の間が字の大きさの 1.5 倍より空けば、別の欄として改行で分ける
function textOf(glyphs) {
  const gs = [...glyphs].sort((a, b) => a.bounds[1] + a.bounds[3] / 2 - (b.bounds[1] + b.bounds[3] / 2));
  const lines = [];
  for (const g of gs) {
    const cy = g.bounds[1] + g.bounds[3] / 2;
    //   字の枠は墨の形の枠（「c」は低く「l」は高い）なので、字の高さでなく字の大きさの半分で同じ行と見る
    const line = lines.find((l) => Math.abs(l.last - cy) < g.font.size * 0.5);
    //   上から順に並べてあるので、その行に最後に足した字と比べる（「“」で始まる行の「g」は、行の初めの字からは遠い）
    if (line) {
      line.gs.push(g);
      line.last = cy;
    } else lines.push({ last: cy, gs: [g] });
  }
  return lines
    .map((l) => {
      const row = l.gs.sort((a, b) => a.bounds[0] - b.bounds[0]);
      let s = '';
      row.forEach((g, i) => {
        if (i) {
          const gap = g.bounds[0] - (row[i - 1].bounds[0] + row[i - 1].bounds[2]);
          s += gap > g.font.size * 1.5 ? '\n' : gap > g.font.size * 0.2 ? ' ' : '';
        }
        s += g.font.text;
      });
      return s;
    })
    .join('\n');
}

// 1 つの画面を出し、字と崩れの印を取る。scroll があれば、その欄を下の端まで送りながら、見えた所を全部集める
async function look(app, screen) {
  await screen.show(app);
  await settle(app);
  const texts = [];
  const marks = [];
  for (let i = 0; i < 40; i++) {
    const text = textOf(await glyphsOf(app, screen.region));
    // 送っても字が変わらなければ、下の端
    if (texts.at(-1) === text) break;
    texts.push(text);
    const all = await app.painted({ x: 0, y: 0, w: 4000, h: 4000 });
    marks.push(...layoutMarks(await app.elements(''), all.glyphs, [W, H]));
    if (!screen.scroll) break;
    await app.wheel(screen.scroll, 4);
    await settle(app);
  }
  await screen.hide(app);
  await settle(app);
  return { text: texts.join('\n'), marks };
}

const squash = (s) => s.replace(/\s+/g, '');

describe('（jade-rs）英語の画面', () => {
  it('（jade-rs）設定で English を選べば、訳した画面が英語で出て、かな・漢字と、日本語の画面に無い崩れが出ない', async () => {
    const seen = { ja: [], en: [] };
    for (const lang of ['ja', 'en']) {
      const app = await App.launch({ files: FILES, uiState: { sideStatusOpen: true, sideTagsOpen: true }, prefs: { treeExts: 'xlsx', ...(lang === 'en' ? { language: 'en' } : {}) } });
      try {
        await app.resize(W, H);
        for (const screen of SCREENS) seen[lang].push(await look(app, screen));
      } finally {
        app.kill();
      }
    }
    const problems = [];
    SCREENS.forEach((screen, i) => {
      const { text, marks } = seen.en[i];
      // (a) 出るはずの英語（字の間の空白は、描いた字に入らないので比べない）
      const missing = screen.expect.filter((w) => !squash(text).includes(squash(w)));
      if (missing.length) problems.push(`${screen.name}: 英語が出ない: ${missing.join(' / ')}（出た字: ${text.slice(0, 600).split('\n').join(' ¦ ')}）`);
      // (b) かな・漢字
      let rest = text;
      for (const a of ALLOWED) rest = rest.split(a).join('');
      const ja = [...new Set(rest.match(JA) ?? [])];
      if (ja.length) problems.push(`${screen.name}: 日本語が出る: ${ja.slice(0, 20).join(' / ')}`);
      // (c) 日本語の同じ画面に無い崩れ
      const diff = layoutDiff(seen.ja[i].marks, marks).filter((m) => !BY_DESIGN.has(m.key));
      if (diff.length) problems.push(`${screen.name}: 日本語の画面に無い崩れ:\n${diff.map((m) => `    ${m.kind}: ${m.detail}`).join('\n')}`);
    });
    // 日本語の画面は、今までどおり日本語で出る（英語の表を引いていない）
    const jaText = seen.ja.map((s) => s.text).join('');
    assert.equal(/Appearance|Open settings/.test(jaText), X(false, true), '日本語の画面に英語が出る');
    assert.equal(problems.length, X(0, -1), `英語の画面の崩れが ${problems.length} 件:\n${problems.join('\n')}`);
  });

  // 起動の言語（docs/i18n.md の「言語の決め方」）: 英語の Windows（JADE_OS_LANG=en）の上で、新しく入れた人は英語、
  //   今の利用者（jade-gpui の設定があって言語を選んでいない・Electron 版から引き継いだ）は日本語のまま（2026-12-09 のユーザーの決め）
  it('（jade-rs）英語の Windows で、新しく入れた人は英語、今の利用者と Electron 版から引き継いだ人は日本語で起動する', async () => {
    const homeText = async (opts) => {
      const app = await App.launch({ files: FILES, env: { JADE_OS_LANG: 'en' }, ...opts });
      try {
        await app.target('#home');
        await settle(app);
        return textOf(await glyphsOf(app, /^home$/));
      } finally {
        await app.close();
      }
    };
    // JA は g 付き（match で使う）なので、ここでは g の無い写しで見る
    const ja = new RegExp(JA.source, 'u');
    const isEn = (t) => t.includes('New note') && !ja.test(t);
    const fresh = await homeText({});
    const current = await homeText({ prefs: { appearance: 'dark' } });
    const fromElectron = await homeText({
      beforeStart: (app) => {
        // ケースの一時の APPDATA の下だけに置く（ユーザーの %APPDATA%\Jade には触らない）
        mkdirSync(join(app.appData, 'Jade'), { recursive: true });
        writeFileSync(join(app.appData, 'Jade', 'ui-state.json'), JSON.stringify({ prefs: { theme: 'dark' } }));
      },
    });
    assert.deepEqual(
      [isEn(fresh), isEn(current), isEn(fromElectron)],
      [true, false, false],
      `新しく入れた人: ${fresh.slice(0, 80)} / 今の利用者: ${current.slice(0, 80)} / Electron 版から: ${fromElectron.slice(0, 80)}`,
    );
  });

  // 配色の名前の重なりは、画面に出ている名前で見る（日本語の名前だけで見ると、英語の画面で標準の配色と同じ名前が 2 つ並ぶ）
  it('（jade-rs）英語の画面でも、標準の配色と同じ名前（Dusk）では保存できない', async () => {
    const app = await App.launch({ files: FILES, prefs: { language: 'en' } });
    try {
      await app.resize(W, H);
      await app.key('Ctrl+,');
      await app.waitFor((s) => s.settings, { message: '設定画面が出ません' });
      // 「別名で保存…」が見える所まで、設定の本文を送る
      for (let i = 0; i < 40; i++) {
        const body = await app.target('#set-body');
        const b = (await app.elements('md-scheme-new')).find((e) => e.id === 'md-scheme-new')?.bounds;
        if (b && b[1] >= body[1] && b[1] + b[3] <= body[1] + body[3]) break;
        await app.scroll('#set-body', body[3] * 0.4);
      }
      await app.click('#md-scheme-new');
      const named = (s) => Object.keys(s.targets).find((k) => k.startsWith('input:md-scheme-name:'));
      // 名前の欄は、出た時にフォーカスと全部の選択を持つ（settings.rs の open_scheme_name）
      await app.waitFor(named, { message: '名前の行が出ません' });
      await app.key('Ctrl+A');
      await app.type('Dusk');
      await app.key('Enter');
      const note = (s) => Object.keys(s.targets).find((k) => k.startsWith('md-scheme-state:') && k.includes('Dusk'));
      await app.waitFor((s) => note(s) || !named(s), { message: '保存も注意も起きません' });
      const saved = (app.appFile('ui-state.json')?.prefs?.mdSchemes ?? []).map((x) => x.name);
      assert.equal(saved.includes('Dusk'), X(false, true), `標準の配色と同じ名前で保存できた（${saved.join(' / ')}）`);
    } finally {
      app.kill();
    }
  });
  // F1 のヘルプと AI 向けの書式ガイドは、画面の言語の版を出す（段 D。assets/help.en.md・ai-guide.en.md）。
  //   インラインのコードは、開きと同じ数のバッククォートで閉じる（数の違う並びを閉じと取ると、範囲がずれる）。
  //   コードの例（`「` の自動で閉じる記号・`パスワード` の伏せ字の名前など）は、英語の版でも書く字なので数えない
  const proseJa = (md) => {
    const prose = md.replace(/^(`{3,}|~{3,})[^\n]*\n[\s\S]*?^\1\s*$/gm, '').replace(/(?<!`)(`+)(?!`)[^\n]*?(?<!`)\1(?!`)/g, '');
    return prose.match(new RegExp(JA.source, 'gu')) ?? [];
  };

  it('（jade-rs）英語の画面で F1 を押すと英語のヘルプが出て、言語を日本語にすると、開いたままのヘルプも日本語になる', async () => {
    const app = await App.launch({ files: FILES, prefs: { language: 'en' } });
    try {
      await app.key('F1');
      const en = (await app.waitFor((s) => s.doc?.file === 'ヘルプ' && s.doc.text, { message: 'ヘルプが開きません' })).doc.text;
      assert.equal(en.split('\n')[0], '# Jade reference', `英語のヘルプの題が違う: ${en.split('\n')[0]}`);
      assert.deepEqual(proseJa(en).slice(0, 10), [], '英語のヘルプの地の文に日本語の字がある');
      // 設定で言語を日本語にする（設定の画面で選ぶのと同じく、設定を当て直す）
      await app.setPrefs({ language: 'ja' });
      const ja = await app.waitFor((s) => s.doc?.file === 'ヘルプ' && s.doc.text.startsWith('# Jade リファレンス'), {
        message: '言語を日本語にしても、開いているヘルプが日本語になりません',
      });
      assert.equal(ja.tabs.filter((t) => t.file === 'ヘルプ').length, 1, 'ヘルプのタブが 2 つになった');
    } finally {
      app.kill();
    }
  });

  it('（jade-rs）英語の画面で書式ガイドを置くと、英語の AGENTS.md と CLAUDE.md を置く', async () => {
    const app = await App.launch({ files: FILES, prefs: { language: 'en' } });
    try {
      await app.command('Add format guide for AI to folder (AGENTS.md)');
      await app.waitFor(() => app.exists('AGENTS.md') && app.exists('CLAUDE.md'), { message: 'AGENTS.md・CLAUDE.md が置かれません' });
      const agents = app.file('AGENTS.md');
      assert.equal(agents.split('\n')[0], '# About this folder (format guide for AI)');
      assert.deepEqual(proseJa(agents).slice(0, 10), [], '英語の AGENTS.md の地の文に日本語の字がある');
      assert.deepEqual(proseJa(app.file('CLAUDE.md')), [], '英語の CLAUDE.md に日本語の字がある');
    } finally {
      app.kill();
    }
  });
});
