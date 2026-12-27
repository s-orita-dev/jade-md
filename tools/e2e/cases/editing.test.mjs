// Electron 版の test/e2e/editing.test.js を書き起こしたもの。本文の編集のキー操作（装飾・複数カーソル・行の操作・元に戻す・リスト・入力補完・折りたたみ・表）
//   編集欄の中は、状態の editing（apps/jade-gpui/src/editor/e2e.rs の e2e_view）で見る。
//   Electron 版が DOM の要素の位置（getBoundingClientRect）で押す所は、本文の位置からカーソルを描く所（editing.point）を求めて押す。
import assert from 'node:assert/strict';
import { describe, it, before, after, App, known, X, waitUntil, withApp } from '../lib.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

describe('本文の編集のキー操作', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '編集.md': '', 'リンク先.md': '# リンク先\n' } });
    await app.openMemo('編集');
  });
  after(() => app?.kill());

  // 本文を text にして、from〜to を選んでから keys を押す。押した後の本文を返す
  async function withSelection(text, from, to, ...keys) {
    await app.setDoc(text);
    await app.select(from, to);
    for (const k of keys) await app.key(k);
    return app.doc();
  }

  // 編集欄の中の状態（editor/e2e.rs の e2e_view）
  const ed = async () => (await app.state()).editing;

  // 本文の位置（UTF-16）にカーソルを描く所 { x, y: 行の真ん中 }。行が描かれるまで待つ
  async function at(pos) {
    const p = await waitUntil(() => app.point(pos), { message: `位置 ${pos} の行が描かれない` });
    return { x: p.x, y: p.y + p.h / 2 };
  }

  // 選んでいる文字（主の選択）
  async function selected() {
    const s = await app.state();
    const [a, h] = s.doc.selection;
    return s.doc.text.slice(Math.min(a, h), Math.max(a, h));
  }

  // カーソルのある行の番号（1 から。Electron 版の doc.lineAt(head).number）
  async function caretLine() {
    const s = await app.state();
    return s.doc.text.slice(0, s.doc.selection[1]).split('\n').length;
  }

  // 書式の一覧（Electron 版の format.js の COMMANDS。右クリック・/ コマンドと同じもの）から実行する
  const runFormat = (label) => app.area('editing', 'format', { label });

  // 設定画面の項目が見えるまで、頁を下へ送る（窓の高さ 800 では、本文の頁の「表示」の項目は下に隠れている）
  async function revealSetting(key) {
    for (let i = 0; i < 20 && !(await app.shown(`#${key}`)); i++) await app.scroll('#set-body', 200);
  }

  // 設定画面の「本文」の頁で、項目のチェックを押して閉じる（Electron 版の #btn-settings → #settings-nav [data-pane="editor"] → #pref-…）
  async function toggleInSettings(key) {
    await app.key('Ctrl+,');
    await app.waitFor((s) => s.settings !== null, { message: '設定画面が開きません' });
    await app.click('#set-page-1');
    await app.waitFor((s) => s.settings === '本文', { message: '設定の「本文」の頁が開きません' });
    await revealSetting(key);
    await app.click(`#${key}`);
    await app.key('Escape');
    await app.waitFor((s) => s.settings === null, { message: '設定画面が閉じません' });
  }

  it('Ctrl+B / Ctrl+I / Ctrl+E / Ctrl+Shift+X: 選んだ文字を装飾する', async () => {
    assert.equal(await withSelection('abc', 0, 3, 'Ctrl+B'), X('**abc**', '*abc*'));
    assert.equal(await withSelection('abc', 0, 3, 'Ctrl+I'), '*abc*');
    assert.equal(await withSelection('abc', 0, 3, 'Ctrl+E'), '`abc`');
    assert.equal(await withSelection('abc', 0, 3, 'Ctrl+Shift+X'), '~~abc~~');
  });

  it(
    'Ctrl+I: 太字の文字に押すと太字＋斜体になり、太字は外れない',
    async () => {
      assert.equal(await withSelection('前 **太字** 後', 4, 6, 'Ctrl+I'), X('前 ***太字*** 後', '前 *太字* 後'), '外側を選んでいない');
      assert.equal(await withSelection('前 **太字** 後', 2, 8, 'Ctrl+I'), '前 ***太字*** 後', '記号ごと選んだ');
      // 太字＋斜体からは、斜体だけを外す
      assert.equal(await withSelection('前 ***太字*** 後', 5, 7, 'Ctrl+I'), '前 **太字** 後');
      assert.equal(await withSelection('前 *斜体* 後', 3, 5, 'Ctrl+I'), '前 斜体 後');
    },
  );

  it('区切り線: 文字のある行で入れても、その行を見出しにしない', async () => {
    await app.setDoc('段落の行\n次の段落', 2);
    await runFormat('区切り線');
    assert.equal(await app.doc(), X('段落の行\n\n---\n\n次の段落', '段落の行\n---\n次の段落'));
    // 空の行でも、直前が文字の行なら空行を挟む
    await app.setDoc('段落の行\n', 5);
    await runFormat('区切り線');
    assert.equal(await app.doc(), '段落の行\n\n---\n');
    await app.select(0, 0);
    assert.ok(!(await ed()).kinds[0].startsWith('Heading'), '段落が見出しになった');
  });

  it('装飾を解除: 装飾の記号だけを外し、単語の中の _ や装飾でない * は残す', async () => {
    const text = 'my_var_name と a * b と **太字** と `code` と ~~消~~';
    await app.setDoc(text);
    await app.select(0, text.length);
    await runFormat('装飾を解除');
    assert.equal(await app.doc(), X('my_var_name と a * b と 太字 と code と 消', '（外した値）'));
    // 装飾の中の文字だけを選んでも、その装飾を外す
    await app.setDoc('前 **太字** 後');
    await app.select(4, 6);
    await runFormat('装飾を解除');
    assert.equal(await app.doc(), '前 太字 後');
  });

  it(
    'Ctrl+B: 前後の空白は囲まず、複数行は行頭の記号を除いて行ごとに囲む',
    async () => {
      // 閉じの ** の前が空白だと太字にならないので、空白は外に出す
      assert.equal(await withSelection('abc def ghi', 4, 8, 'Ctrl+B'), X('abc **def** ghi', 'abc **def **ghi'), '空白を囲んだ');
      // 箇条書き・見出しの記号ごと囲むと崩れるので、記号の後ろを行ごとに囲む（空の行は飛ばす）
      assert.equal(await withSelection('- a\n- b', 0, 7, 'Ctrl+B'), '- **a**\n- **b**');
      assert.equal(await withSelection('## 見出し\n\n本文', 0, 10, 'Ctrl+B'), '## **見出し**\n\n**本文**');
      // 囲んだ文字の最初から最後までを選んだままにする（続けて Ctrl+I などを押せるように）
      assert.equal(await selected(), '見出し**\n\n**本文');
    },
  );

  // 本文の 1 行目の上で右クリックして、メニューの項目を押す
  async function contextMenu(label) {
    const p = await at(0);
    await app.clickAt(p.x + 5, p.y, { button: 'right' });
    const s = await app.waitFor((s) => s.editing?.menu, { message: '右クリックのメニューが出ません' });
    const i = s.editing.menu.indexOf(label);
    assert.ok(i >= 0, `右クリックのメニューに「${label}」がありません: ${s.editing.menu}`);
    await app.click(`#ctx-item-0-${i}`);
  }

  // jade-rs の E2E のクリップボードは、アプリのプロセスの中だけ（ほかのテストと取り合わないので、鍵は要らない）
  it('右クリックの切り取り: 選んだ範囲が複数でも、消した文字をすべてコピーする', async () => {
    await app.setDoc('AAA xxx BBB');
    await app.area('editing', 'select_ranges', { ranges: [[0, 3], [8, 11]] });
    await contextMenu('切り取り');
    await app.waitFor((s) => s.doc.text !== 'AAA xxx BBB', { message: '切り取っても消えない' });
    assert.equal(await app.doc(), ' xxx ');
    assert.equal(await app.clipboard(), X('AAA\nBBB', 'AAA'));
  });

  it('右クリックの貼り付け: Ctrl+V と同じく、表計算ソフトのセルは表にする', async () => {
    // 表計算ソフトのセルのコピー（タブ区切りの文字。E2E のクリップボードは文字だけを持つ）
    await app.setClipboard('a\tb\n1\t2\n');
    await app.setDoc('');
    await contextMenu('貼り付け');
    await app.waitFor((s) => s.doc.text.length > 0, { message: '貼り付けられません' });
    assert.equal(await app.doc(), X('| a   | b   |\n| --- | --- |\n| 1   | 2   |', '（外した値）'));
    // ふつうの文字は、そのまま貼り付ける
    await app.setClipboard('ふつうの文字');
    await app.setDoc('');
    await contextMenu('貼り付け');
    await app.waitFor((s) => s.doc.text.length > 0, { message: '貼り付けられません' });
    assert.equal(await app.doc(), 'ふつうの文字');
  });

  it('[[メモ|表示名|…]]: 縦棒が 2 つ以上でも、表示名はリンク先の読み方・HTML の出力と同じ所を出す', async () => {
    await app.setDoc('[[リンク先|表示|余分]]\n\n末尾');
    // カーソルは末尾の行にあるので、1 行目は記号を隠して表示名だけを出す
    const s = await app.waitFor((s) => s.editing?.lines.some((l) => l.ix === 0), { message: '1 行目が描かれない' });
    assert.equal(s.editing.lines.find((l) => l.ix === 0).text, X('表示', '表示|余分'));
  });

  // 実際のホイール操作で確かめる。拡大・縮小は編集欄の倍率だけが変わり、設定の文字サイズは変えない。
  //   Electron 版はマウスの 1 目盛り（deltaY 120）を送る。Windows の 1 目盛りは、GPUI では「行」の量
  //   （ScrollDelta::Lines。行数は OS の設定「一度にスクロールする行数」で、既定は 3 行。vendor/gpui/src/platform/windows/events.rs）で届き、
  //   アプリは Chromium と同じく 1 行を 100/3px と読む（vendor/gpui/src/interactive.rs の WHEEL_LINE_PX）。E2E の wheel は、Windows と同じ形（OS の設定の行数の Lines）で 1 目盛りを送る
  it(
    'Ctrl+ホイール: 本文を拡大・縮小する（設定の文字サイズと画面全体は変えない）',
    async () => {
      await app.setDoc('本文の行');
      const p = await at(0);
      const prefs = () => app.appFile('ui-state.json').prefs ?? {};
      const before = await app.state();
      const fontBefore = prefs().fontSize;
      // 奥へ 1 目盛り回す（拡大）。Windows が送るのと同じ形（1 目盛り = OS の設定の行数の Lines）で送る
      const wheel = (notches) => app.wheelAt(p.x + 40, p.y, notches, { mods: 'Ctrl' });
      await wheel(-1);
      const s = await app.waitFor((s) => s.editing.zoom !== 1, { message: '拡大しません' });
      try {
        assert.ok(Math.abs(s.editing.zoom - X(1.1, 1.3)) < 1e-4, `1 目盛りで 10% 変わらない（倍率 ${s.editing.zoom}）`);
        assert.equal(prefs().fontSize, fontBefore, '設定の文字サイズまで変わった');
        assert.equal(s.scale, before.scale, '画面全体が拡大縮小された');
      } finally {
        await wheel(1); // 元に戻す
      }
      await app.waitFor((s) => s.editing.zoom === 1, { message: '倍率が戻りません' });
    },
  );

  // 括弧の自動補完。[ と ` は、[[メモへのリンク]]・コードブロックを書くので閉じない
  it('括弧の自動補完: ( { 「 は閉じる記号も入り、[ と ` は閉じない', async () => {
    const typed = async (text) => (await app.setDoc(''), await app.keyText(text), app.doc());
    assert.equal(await typed('('), X('()', '('));
    assert.equal(await typed('{'), '{}');
    assert.equal(await typed('「'), '「」');
    assert.equal(await typed('（'), '（）');
    assert.equal(await typed('"'), '""');
    assert.equal(await typed('['), '[', '[ が閉じると [[メモへのリンク]] が書けない');
    assert.equal(await typed('`'), '`', '` が閉じるとコードブロックが書けない');
    assert.equal(await typed('(a)'), '(a)', '閉じ括弧を打つと重なってしまう');
  });

  it('括弧の自動補完: 文字を選んでから打つと囲み、Backspace で空の括弧を両方消す', async () => {
    await app.setDoc('abc');
    await app.select(0, 3);
    await app.keyText('「');
    assert.equal(await app.doc(), X('「abc」', '「'));
    await app.setDoc('');
    await app.keyText('(');
    await app.key('Backspace');
    assert.equal(await app.doc(), '');
  });

  it('Ctrl+K: 選んだ文字をリンクにする', async () => {
    assert.match(await withSelection('abc', 0, 3, 'Ctrl+K'), X(/^\[abc\]\(/, /^（外した値）$/));
  });

  it('Ctrl+D: 同じ文字を順に選び、まとめて書き換える', async () => {
    await app.setDoc('foo bar foo', 1);
    await app.key('Ctrl+D', 2);
    await app.type('X');
    assert.equal(await app.doc(), X('X bar X', 'X bar foo'));
  });

  it('Alt+↓ / Shift+Alt+↓ / Ctrl+Shift+K: 行の移動・複製・削除', async () => {
    assert.equal(await withSelection('一\n二\n三', 0, 0, 'Alt+Down'), X('二\n一\n三', '（外した値）'));
    assert.equal(await withSelection('一\n二', 0, 0, 'Shift+Alt+Down'), '一\n一\n二');
    assert.equal(await withSelection('一\n二\n三', 2, 2, 'Ctrl+Shift+K'), '一\n三');
  });

  // 2026-11-30 に無作為の操作のテスト（claude/post2-random-tests の random-editor）が見つけた。配った 2.0.0 にある（R105）。
  //   選択の終わりが最後の空の行の頭（本文の末尾）にあると、その行は選んだ行に含めないが、移した後に選択の両端を
  //   「下の行の長さ＋1」ずらすので、本文の外を指し、行の数え直し（mod.rs の doc_stats）が範囲の外を切り出して落ちた。
  //   CodeMirror は、下へ移した後の選択を本文の長さで抑える（@codemirror/commands の moveLine。dist/index.js 1415 行）
  it('（jade-rs）本文の末尾から前の行まで後ろ向きに選んで Alt+↓ を押しても落ちず、選択は本文の中', () =>
    withApp({ files: { '移す.md': '' } }, async (a) => {
      await a.openMemo('移す');
      const doc = '# 見出し\n\n本文 **太字** と `code` と [[メモ]] と #タグ\n';
      await a.setDoc(doc);
      const from = doc.length - ' と #タグ\n'.length;
      await a.select(doc.length, from);
      await a.key('Alt+ArrowDown');
      // 本文の行を、最後の空の行と入れ替える（CodeMirror と同じ）
      assert.equal(await a.doc(), '# 見出し\n\n\n本文 **太字** と `code` と [[メモ]] と #タグ');
      const s = (await a.state()).editing.selections[0];
      assert.deepEqual(s, X([doc.length, from + 1], [doc.length + 1, from + 1]), '選択が本文の末尾で抑えられていない');
      // 続けて打っても落ちない
      await a.key('ArrowLeft');
      await a.type('x');
      assert.equal(a.exited, null, 'アプリが落ちた');
    }));

  // R109: 後ろ向きに複数行を選んで箇条書きにすると落ちた（無作為テストの長い回しが見つけた。配った 2.0.0 にある）。
  //   行の頭の書式（箇条書き・番号付き・チェック・見出し）は、書き換えた後のカーソルを「選んだ行の塊の末尾からの距離」で決めていて、
  //   カーソルが最後の行に無いと、前の行の頭に足した記号の分だけずれ、字の途中を指し、補完（assist.rs の update_completion）が切り出して落ちた
  it('（jade-rs）後ろ向きに複数行を選んで箇条書きにしても、落ちない', () =>
    withApp({ files: { '箇条.md': '' } }, async (a) => {
      await a.openMemo('箇条');
      await a.setDoc('>|[|見出し\n---\n\n本文 $x$ と ~~消し~~ と *斜体*\n\n---\n');
      await a.select(37, 12);
      await a.key('Ctrl+Shift+8');
      assert.equal(a.exited, null, 'アプリが落ちた');
      assert.match(await a.doc(), /^- 本文/m, '箇条書きにならない');
    }));

  // 選択を書き換える操作の全部 × 後ろ向きの選択（複数行・行の途中・本文の端）× 日本語を含む行。落ちず、選択が本文の中にある
  it('（jade-rs）書式・行の操作を、日本語の行で後ろ向きに選んで押しても、落ちず、選択は本文の中', () =>
    withApp({ files: { '和文.md': '' } }, async (a) => {
      await a.openMemo('和文');
      const docs = ['本文 と 漢字\n二行目 かな\n三行目', '- 項目 一\n- 項目 二\n', '# 見出し\n本文 **太字**\n\n終わり', '> 引用 かな\n> 二行目'];
      const keys = ['Ctrl+Shift+7', 'Ctrl+Shift+8', 'Ctrl+Shift+9', 'Ctrl+Alt+1', 'Ctrl+Alt+2', 'Ctrl+Alt+0', 'Ctrl+/', 'Alt+A', 'Ctrl+B', 'Ctrl+E', 'Ctrl+Shift+X', 'Ctrl+K', 'Tab', 'Shift+Tab', 'Ctrl+]', 'Ctrl+[', 'Alt+ArrowDown', 'Alt+ArrowUp', 'Shift+Alt+ArrowDown', 'Shift+Alt+ArrowUp', 'Ctrl+Shift+K', 'Ctrl+Enter'];
      for (const doc of docs) {
        const n = doc.length;
        const second = doc.indexOf('\n') + 1;
        // 後ろ向き: 末尾から 1 行目の途中へ・2 行目の途中から 1 行目の途中へ・末尾から先頭へ・2 行目の頭から 1 行目の途中へ
        const picks = [[[n, 2]], [[second + 3, 1]], [[n, 0]], [[second, 3]], [[n - 1, second + 1]]];
        for (const key of keys) {
          for (const ranges of picks) {
            await a.setDoc(doc);
            await a.select(ranges[0][0], ranges[0][1]);
            await a.key(key);
            const what = `${JSON.stringify(doc)} を ${JSON.stringify(ranges)} で選んで ${key}`;
            assert.equal(a.exited, null, `${what}: アプリが落ちた`);
            const s = await a.state();
            const len = (await a.doc()).length;
            for (const [x, y] of s.editing.selections) assert.ok(x <= X(len, -1) && y <= X(len, -1), `${what}: 選択が本文の外（${x}, ${y} / ${len}）`);
            // リンクの窓などが開いたら閉じる
            if (s.modal || s.editing.completion) await a.key('Escape');
          }
        }
      }
    }));

  // R105 と同じ形の穴を探す: 選択を付け替える操作の全部を、後ろ向き・本文の先頭や末尾にかかる・末尾に改行が無い・空の本文・
  //   空の行・複数カーソル、の組で押し、落ちず、選択が本文の中にあることを見る
  it('（jade-rs）行の移動・複製・削除・字下げ・見出し・チェック・行の選択を、本文の端にかかる選択で押しても、落ちず、選択は本文の中', () =>
    withApp({ files: { '端.md': '' } }, async (a) => {
      await a.openMemo('端');
      const docs = ['', 'a', 'a\n', 'a\nb', 'a\nb\n', '一\n\n二\n', '\n\n', '- x\n  - y\n'];
      const keys = ['Alt+ArrowDown', 'Alt+ArrowUp', 'Shift+Alt+ArrowDown', 'Shift+Alt+ArrowUp', 'Ctrl+Shift+K', 'Tab', 'Shift+Tab', 'Ctrl+]', 'Ctrl+[', 'Ctrl+Alt+1', 'Ctrl+Alt+0', 'Ctrl+Enter', 'Alt+L'];
      for (const doc of docs) {
        const n = doc.length;
        const mid = Math.floor(n / 2);
        const picks = [[[0, 0]], [[n, n]], [[n, 0]], [[0, n]], [[n, mid]], [[mid, n]], [[0, 0], [n, n]], [[mid, mid], [n, n]]];
        for (const key of keys) {
          for (const ranges of picks) {
            await a.setDoc(doc);
            if (ranges.length === 1) await a.select(ranges[0][0], ranges[0][1]);
            else await a.area('editing', 'select_ranges', { ranges });
            await a.key(key);
            const s = await a.state();
            const what = `${JSON.stringify(doc)} を ${JSON.stringify(ranges)} で選んで ${key}`;
            assert.equal(a.exited, null, `${what}: アプリが落ちた`);
            const len = (await a.doc()).length;
            for (const [x, y] of s.editing.selections) assert.ok(x <= X(len, -1) && y <= X(len, -1), `${what}: 選択が本文の外（${x}, ${y} / ${len}）`);
          }
        }
      }
    }));

  it('Ctrl+Z / Ctrl+Y: 入力を元に戻し、やり直す', async () => {
    await app.setDoc('前');
    await sleep(600); // 0.5 秒以内の変更は 1 回の「元に戻す」にまとまるので、人が打つのと同じく間を空ける
    await app.type('後ろ');
    assert.equal(await app.doc(), '前後ろ');
    await app.key('Ctrl+Z');
    assert.equal(await app.doc(), X('前', '（外した値）'));
    await app.key('Ctrl+Y');
    assert.equal(await app.doc(), '前後ろ');
  });

  it('リスト: Enter で記号を続け、空の項目の Enter で抜ける', async () => {
    await app.setDoc('- [ ] 牛乳');
    await app.key('Enter');
    assert.equal(await app.doc(), X('- [ ] 牛乳\n- [ ] ', '（外した値）'));
    await app.key('Enter');
    assert.equal(await app.doc(), '- [ ] 牛乳\n');
  });

  it('Tab / Shift+Tab: 箇条書きを字下げ・戻す', async () => {
    await app.setDoc('- 親\n- 子', 6);
    await app.key('Tab');
    assert.match(await app.doc(), X(/^- 親\n\s+- 子$/, /^（外した値）$/));
    await app.key('Shift+Tab');
    assert.equal(await app.doc(), '- 親\n- 子');
  });

  it('Tab / Shift+Tab: 番号付きリストの下では、3 字字下げして入れ子にし、番号を 1 から振る', async () => {
    await app.setDoc('1. 親\n2. 子', 8);
    await app.key('Tab');
    assert.equal(await app.doc(), X('1. 親\n   1. 子', '1. 親\n  2. 子'));
    await app.key('Shift+Tab');
    assert.equal(await app.doc(), '1. 親\n2. 子');
  });

  it('/ コマンド: パス（/etc）を打って Enter を押すと、書式を入れずに改行する', async () => {
    await app.setDoc('');
    await app.type('設定は /etc');
    await sleep(300); // 候補が出るなら出るまで待つ
    assert.equal((await ed()).completion, null, '/etc で候補が出た');
    await app.key('Enter');
    assert.equal(await app.doc(), X('設定は /etc\n', '（外した値）'));
  });

  it('Ctrl+Alt+数字・Ctrl+Shift+7/8/9: 見出し・リストにする（タブは切り替わらない）', async () => {
    const tab = async () => (await app.state()).doc.title;
    const before = await tab();
    await app.setDoc('項目', 1);
    await app.key('Ctrl+Alt+2');
    assert.equal(await app.doc(), X('## 項目', '# 項目'));
    assert.equal(await tab(), before, 'Ctrl+Alt+2 でタブが切り替わった');
    await app.key('Ctrl+Alt+0');
    assert.equal(await app.doc(), '項目');
    await app.key('Ctrl+Shift+8');
    assert.equal(await app.doc(), '- 項目');
    await app.key('Ctrl+Shift+7');
    assert.equal(await app.doc(), '1. 項目');
    await app.key('Ctrl+Shift+9');
    assert.equal(await app.doc(), '- [ ] 項目');
  });

  it('Ctrl+Enter: チェックリストのチェックを付ける・外す', async () => {
    await app.setDoc('- [ ] 牛乳', 3);
    await app.key('Ctrl+Enter');
    assert.equal(await app.doc(), X('- [x] 牛乳', '（外した値）'));
    await app.key('Ctrl+Enter');
    assert.equal(await app.doc(), '- [ ] 牛乳');
  });

  it('文字を選んで * ` [ を打つと囲む（* を 2 回で太字）', async () => {
    await app.setDoc('abc');
    await app.select(0, 3);
    await app.keyText('**');
    assert.equal(await app.doc(), X('**abc**', '*abc*'));
    await app.setDoc('abc');
    await app.select(0, 3);
    await app.keyText('`');
    assert.equal(await app.doc(), '`abc`');
    await app.setDoc('abc');
    await app.select(0, 3);
    await app.keyText('[');
    assert.equal(await app.doc(), '[abc]');
  });

  // app.type は、IME で確定した文字を入れる口（GPUI の commit_text。OS の IME の確定と同じ道）を通る。
  //   Electron 版は compositionend が起きたことも数えるが、jade-rs には compositionend にあたる出来事が無い（確定は commit_text の 1 回）
  it('日本語入力で確定した「 に 」を足し、続けて 」 を打っても重ねない', async () => {
    await app.setDoc('');
    await app.type('「');
    assert.equal(await app.doc(), X('「」', '「'));
    await app.type('こんにちは');
    await app.type('」');
    assert.equal(await app.doc(), '「こんにちは」');
  });

  it('文字を選んで URL を貼り付けると、リンクにする', async () => {
    await app.setDoc('資料はこちら');
    await app.select(3, 6);
    await app.setClipboard('https://a.example/b');
    await app.key('Ctrl+V');
    assert.equal(await app.doc(), X('資料は[こちら](https://a.example/b)', '資料はhttps://a.example/b'));
  });

  // 行の、画面に出した文字（記号を隠していれば、隠した後の文字）
  async function lineText(ix) {
    const s = await app.waitFor((s) => s.editing?.lines.some((l) => l.ix === ix), { message: `${ix + 1} 行目が描かれない` });
    return s.editing.lines.find((l) => l.ix === ix).text;
  }

  // 本文の位置 pos の、描いた字の色（#rrggbbaa）
  async function glyphColorAt(pos) {
    const p = await at(pos);
    const q = await at(pos + 1);
    const g = (await app.send('painted', { x: p.x + 1, y: p.y - 2, w: Math.max(1, q.x - p.x - 2), h: 4 })).glyphs;
    assert.ok(g.length > 0, `位置 ${pos} に字が描かれていない`);
    return g[0].color;
  }

  it(
    'Markdown の記号を常に表示: コマンドパレットと設定画面で切り替え、開いている編集欄にすぐ反映する',
    async () => {
      await app.setDoc('## 見出し\n\n本文');
      assert.equal(await lineText(0), '見出し', '既定（カーソルの所だけ記号）で # が見えている');
      await app.command('Markdown の記号を常に表示する');
      await app.waitFor((s) => s.editing?.lines.find((l) => l.ix === 0)?.text === '## 見出し', { message: 'コマンドで記号が見えるようになりません' });
      // [[メモ|表示名]]: 記号とリンク先は控えめにし、表示名だけをリンクの見た目にする
      const wiki = '## 見出し\n\n[[リンク先|表示名]] を見る';
      await app.setDoc(wiki);
      assert.equal(await lineText(2), '[[リンク先|表示名]] を見る');
      const base = wiki.indexOf('[[');
      const markColor = await glyphColorAt(base); // [[ の色
      const nameColor = await glyphColorAt(wiki.indexOf('表示名')); // 表示名の色
      assert.notEqual(markColor, X(nameColor, markColor), '表示名だけをリンクの色にしていない（記号と表示名が同じ色）');
      // リストの記号は、ほかの記号（薄い色）ではなく強調色で描く。強調色は、見出しの記号の色と同じではない
      await app.setDoc('## 見出し\n\n- 項目');
      const listMark = await glyphColorAt('## 見出し\n\n'.length);
      const headMark = await glyphColorAt(0);
      assert.notEqual(listMark, headMark, 'リストの記号が強調色になっていない');
      await app.setDoc('## 見出し\n\n本文');
      // 設定画面のチェックも、コマンドで変えた値になっている。外すと元に戻る
      assert.equal((await ed()).prefs.alwaysShowMarks, true, '設定画面のチェックが付いていない');
      await toggleInSettings('alwaysShowMarks');
      await app.waitFor((s) => s.editing?.lines.find((l) => l.ix === 0)?.text === '見出し', { message: '設定画面で外しても記号が残ります' });
    },
  );

  // カーソルの行の強調（行を包む箱に敷いた地）。行の枠と同じ高さで、行の幅の半分より広い地を探す
  async function highlighted() {
    const s = await app.state();
    const out = [];
    for (const l of s.editing.lines) {
      const [x, y, w, h] = l.rect;
      const { quads } = await app.send('painted', { x: x + w / 2, y: y + h / 2, w: 1, h: 1 });
      const band = quads.some((q) => q.background && !q.background.endsWith('00') && q.bounds[3] <= h * 1.6 && q.bounds[3] >= h * 0.6 && q.bounds[2] >= w / 2);
      if (band) out.push(s.doc.text.split('\n')[l.ix]);
    }
    return out;
  }

  // 行番号の欄（本文の文字の左）に描いた字 [{ line: 行の番号, color }]
  async function gutterGlyphs() {
    const s = await app.state();
    const out = [];
    for (const l of s.editing.lines) {
      const [x, y, , h] = l.rect;
      const { glyphs } = await app.send('painted', { x: Math.max(0, x - 80), y: y + h / 2 - 1, w: 76, h: 2 });
      for (const g of glyphs) out.push({ line: l.ix, color: g.color });
    }
    return out;
  }

  // 設定「カーソルのある行を強調する」（既定はオフ）。色が選択・コードブロックを隠さないことは selection.test.mjs で確かめる
  it('カーソルの行の強調: 既定はオフ。コマンドパレットと設定画面で切り替え、カーソルの行と、その行番号に印が付く', async () => {
    await app.setDoc('一\n二\n三', 3); // 「二」の行にカーソル
    assert.deepEqual(await highlighted(), [], '既定で、カーソルの行に印が付いている');
    await app.command('カーソルのある行を強調する');
    await waitUntil(async () => (await highlighted()).length > 0, { message: 'コマンドで強調になりません' });
    assert.deepEqual(await highlighted(), X(['二'], ['一']));
    // 行番号をオンにすると、その行の番号は強調の色（--active-line-no。全テーマで本文の文字の色）で、ほかの番号と違う色になる
    await app.setPrefs({ lineNumbers: true });
    const nos = await waitUntil(async () => {
      const g = await gutterGlyphs();
      return g.some((x) => x.line === 1) && g.some((x) => x.line !== 1) ? g : null;
    }, { message: '行番号が出ない' });
    const text = await glyphColorAt(2); // 「二」の字の色（本文の文字の色）
    await app.setPrefs({ lineNumbers: false });
    const cur = nos.find((x) => x.line === 1).color;
    const other = nos.find((x) => x.line !== 1).color;
    assert.equal(cur, text, 'カーソルの行の番号が、強調の色でない');
    assert.notEqual(cur, other, 'カーソルの行の番号が、ほかの番号と同じ色');
    // カーソルを動かすと印も動く
    await app.select(0, 0);
    assert.deepEqual(await highlighted(), ['一']);
    // 設定画面のチェックも、コマンドで変えた値になっている。外すと印が消える
    assert.equal((await ed()).prefs.activeLine, true, '設定画面のチェックが付いていない');
    await toggleInSettings('activeLine');
    await waitUntil(async () => (await highlighted()).length === 0, { message: '設定画面で外しても印が残ります' });
  });

  it('Markdown の記号を常に表示: 記号を見せている [[メモ]]・脚注は、Ctrl+クリックで開く・説明へ移る（クリックはカーソルを置く）', async () => {
    await app.command('Markdown の記号を常に表示する');
    await app.waitFor((s) => s.editing?.prefs.alwaysShowMarks, { message: '記号を常に表示になりません' });
    const text = '本文 [[リンク先|先へ]] と脚注[^1]\n\n[^1]: 説明';
    await app.setDoc(text);
    // 脚注: 説明の行（3 行目）へ移る
    await app.select(0, 0);
    const fn = await at(text.indexOf('[^1]') + 1);
    await app.clickAt(fn.x + 2, fn.y, { mods: 'Ctrl' });
    assert.equal(await caretLine(), X(3, 1), '脚注の Ctrl+クリックで説明の行へ移らない');
    // [[メモ|表示名]]: クリックはカーソルを置くだけ、Ctrl+クリックで開く（以前は、内側の [ ] を URL の無いリンクと読んで開けなかった）
    const link = await at(text.indexOf('先へ'));
    await app.clickAt(link.x + 2, link.y);
    assert.equal(await caretLine(), 1, 'クリックでカーソルが置けない');
    assert.equal((await app.state()).doc.title, '編集', 'クリックだけで開いてしまった');
    await app.clickAt(link.x + 2, link.y, { mods: 'Ctrl' });
    await app.waitFor((s) => s.doc?.title === 'リンク先', { message: 'Ctrl+クリックで [[メモ]] が開きません' });
    // 戻ったメモで、記号の表示が止まったままになっていない（リンクを押した時点で止め、離す前に別のメモへ移ったため）
    await app.openMemo('編集');
    await app.command('Markdown の記号をカーソルの所だけ表示する');
    await app.setDoc('| a | b |\n| - | - |\n| 1 | 2 |\n\n後ろ');
    await waitUntil(() => app.shown('#jade-table-row-0'), { message: '戻ったメモで記号の表示が止まったまま（カーソルの外の表が描かれない）' });
  });

  it('/ コマンド: /h2 と打って Enter で見出しにする', async () => {
    await app.setDoc('');
    await app.type('/h2');
    await app.waitFor((s) => s.editing?.completion?.items.length > 0, { message: '/ の候補が出ません' });
    await sleep(200); // Electron 版と同じく、候補が出た直後に間を空ける
    await app.key('Enter');
    assert.equal(await app.doc(), X('## ', '（外した値）'));
  });

  it('[[ の補完: メモの名前を選んでリンクにする', async () => {
    await app.setDoc('');
    await app.type('[[リンク');
    await app.waitFor((s) => s.editing?.completion?.items.includes('リンク先'), { message: '[[ の候補にメモが出ません' });
    await sleep(200);
    await app.key('Enter');
    assert.match(await app.doc(), X(/^\[\[リンク先\]\]/, /^（外した値）$/));
  });

  it('Ctrl+Shift+[ / ]: 見出しの中を折りたたむ・開く', async () => {
    await app.setDoc('# 見出し\n本文1\n本文2\n# 次の見出し', 2);
    await app.key('Ctrl+Shift+[');
    await app.waitFor((s) => X(s.editing.folds.length > 0 && s.editing.hidden.includes(1), false), { message: '折りたためません' });
    await app.key('Ctrl+Shift+]');
    await app.waitFor((s) => s.editing.folds.length === 0 && s.editing.hidden.length === 0, { message: '開けません' });
  });

  // 表示中の表のセル（本文の line 行目の col 列。0 から）を押す
  async function clickCell(line, col) {
    const s = await app.waitFor((s) => s.editing?.cells[`${line}:${col}`], { message: `表のセル（${line}:${col}）が描かれない` });
    const [x, y, w, h] = s.editing.cells[`${line}:${col}`];
    await app.clickAt(x + w / 2, y + h / 2);
  }

  it('表: Shift+Alt+F で整え、表示中の表のセルをクリックして編集できる', async () => {
    const raw = '|名前|値|\n|-|-|\n|a|1|';
    await app.setDoc(raw, 3);
    await app.key('Shift+Alt+F');
    const formatted = '| 名前 | 値  |\n| ---- | --- |\n| a    | 1   |';
    assert.equal(await app.doc(), X(formatted, '（外した値）'));
    // カーソルを表の外へ出すと、罫線付きの表になる
    await app.setDoc(formatted + '\n\n後ろ', formatted.length + 4);
    await clickCell(2, 1);
    await app.waitFor((s) => s.editing?.cell?.focused, { message: 'セルの入力欄が出ません' });
    await app.type('0');
    await app.key('Enter');
    assert.match(await app.doc(), /\| a {4}\| 10 {2}\|/);
  });

  it('表: Shift+Alt+→ で列を足し（Ctrl+Z 1 回で戻る）、コマンドパレットで列を消す', async () => {
    const grid = '| 名前 | 値  |\n| ---- | --- |\n| a    | 1   |\n| b    | 2   |';
    await app.setDoc(grid, grid.indexOf('1') + 1);
    await app.key('Shift+Alt+Right');
    assert.equal(await app.doc(), X('| 名前 | 値  |     |\n| ---- | --- | --- |\n| a    | 1   |     |\n| b    | 2   |     |', '（外した値）'));
    await app.key('Ctrl+Z');
    assert.equal(await app.doc(), grid, 'Ctrl+Z 1 回で戻らない');
    // 表示中の表のセルの編集中も、同じキーで足せる（入力の確定と合わせて、Ctrl+Z 1 回で戻る）
    const withTail = grid + '\n\n後ろ';
    await app.setDoc(withTail, withTail.length);
    await clickCell(3, 1);
    await app.waitFor((s) => s.editing?.cell?.focused, { message: 'セルの入力欄が出ません' });
    await app.type('0');
    await app.key('Shift+Alt+Down');
    await app.waitFor((s) => s.editing?.cell?.row === 3 && s.editing.cell.col === 1 && s.editing.cell.focused, { message: '足した行のセルの入力欄が出ません' });
    assert.match(await app.doc(), /\| b {4}\| 20 {2}\|\n\| {6}\| {5}\|\n\n後ろ$/);
    await app.key('Escape');
    await app.key('Ctrl+Z');
    assert.equal(await app.doc(), withTail, 'セルの確定と行の追加が、Ctrl+Z 1 回で戻らない');
    // コマンドパレット: カーソルが表の中にあるときだけ、表の操作が出る
    await app.setDoc(grid, grid.indexOf('1') + 1);
    await app.command('表: この列を削除');
    await app.waitFor((s) => s.doc.text !== grid, { message: '列が消えません' });
    assert.equal(await app.doc(), '| 名前 |\n| ---- |\n| a    |\n| b    |');
    assert.equal((await app.state()).focus, 'editor', 'コマンドのあと、編集欄にフォーカスが戻らない');
  });

  it('（jade-rs）表: 見出しの最後のセルの Tab で列の外へ出て、文字を打って Tab で列を足し続け、Enter で 2 行目へ移る', async () => {
    const grid = '| 名前 | 値  |\n| ---- | --- |\n| a    | 1   |';
    await app.setDoc(grid, grid.indexOf('値') + 1);
    await app.key('Tab');
    await app.type('備考');
    await app.key('Tab');
    const three = '| 名前 | 値  | 備考 |\n| ---- | --- | ---- |\n| a    | 1   |      |';
    assert.equal(await app.doc(), X(three, '（外した値）'));
    // カーソルはまた列の外。続けて打って Enter なら、列を足して 2 行目の最初のセルへ
    await app.type('日付');
    await app.key('Enter');
    await app.type('b');
    assert.equal(await app.doc(), X('| 名前 | 値  | 備考 | 日付 |\n| ---- | --- | ---- | ---- |\n| ab    | 1   |      |      |', '（外した値）'));
  });

  it('（jade-rs）表: 一番下の行の Enter で表の下へ抜け、空の行なら消す（Ctrl+Z 1 回で戻る）', async () => {
    const grid = '| 名前 | 値  |\n| ---- | --- |\n| a    | 1   |';
    await app.setDoc(grid, grid.length - 4);
    await app.key('Tab');
    const added = grid + '\n|      |     |';
    assert.equal(await app.doc(), X(added, '（外した値）'), '最後のセルの Tab で行が増えない');
    await app.key('Enter');
    assert.equal(await app.doc(), grid + '\n\n', '空の行が消えて抜けていない');
    await app.key('Ctrl+Z');
    assert.equal(await app.doc(), added, 'Ctrl+Z 1 回で戻らない');
    // 文字のある一番下の行では、行を足さずに抜ける
    await app.setDoc(grid, grid.length - 4);
    await app.key('Enter');
    await app.type('後ろ');
    assert.equal(await app.doc(), grid + '\n\n後ろ');
  });

  it('（jade-rs）表: 表示中の表のセルの編集中も、Shift+Enter と、空の一番下の行の Enter で表の下へ抜ける', async () => {
    const grid = '| 名前 | 値  |\n| ---- | --- |\n| a    | 1   |';
    const tail = '\n\n\n後ろ';
    await app.setDoc(grid + tail, (grid + tail).length);
    await clickCell(2, 1);
    await app.waitFor((s) => s.editing?.cell?.focused, { message: 'セルの入力欄が出ません' });
    await app.type('0');
    await app.key('Shift+Enter');
    await app.waitFor((s) => !s.editing?.cell, { message: 'セルの編集が終わりません' });
    await app.type('次');
    assert.equal(await app.doc(), X(grid.replace('1  ', '10 ') + '\n\n次\n後ろ', '（外した値）'));
    // Tab で足した空の行は、Enter で消えて抜ける
    await app.setDoc(grid + tail, (grid + tail).length);
    await clickCell(2, 1);
    await app.waitFor((s) => s.editing?.cell?.focused, { message: 'セルの入力欄が出ません' });
    await app.key('Tab');
    await app.waitFor((s) => s.editing?.cell?.row === 2 && s.editing.cell.focused, { message: '足した行のセルの入力欄が出ません' });
    await app.key('Enter');
    await app.waitFor((s) => !s.editing?.cell, { message: 'セルの編集が終わりません' });
    assert.equal(await app.doc(), grid + tail);
  });

  it('（jade-rs）表: 列の外と、表の下の空の行から、Shift+Tab で表に戻る', async () => {
    const grid = '| 名前 | 値  |\n| ---- | --- |\n| a    | 1   |';
    // 見出しの最後のセルから Tab で列の外へ出て、Shift+Tab で戻る
    await app.setDoc(grid, grid.indexOf('値') + 1);
    await app.key('Tab');
    await app.key('Shift+Tab');
    await app.type('段');
    assert.equal(await app.doc(), X(grid.replace('値', '値段'), '（外した値）'));
    // 一番下の行から Enter で抜けて、Shift+Tab で最後のセルへ戻る（空行は足したまま）
    await app.setDoc(grid, grid.length - 4);
    await app.key('Enter');
    await app.key('Shift+Tab');
    await app.type('0');
    assert.equal(await app.doc(), grid.replace('1 ', '10 ') + '\n\n');
  });

  it('（jade-rs）表: 伏せたセルのある表へ Shift+Tab で戻ると、罫線付きの表示のまま編集する', async () => {
    const grid = '| 名前 | パスワード |\n| ---- | ---------- |\n| a    | abc123     |';
    await app.setDoc(grid + '\n\n', grid.length + 2);
    await app.key('Shift+Tab');
    await app.waitFor((s) => s.editing?.cell?.focused && s.editing.cell.row === X(1, 9) && s.editing.cell.col === 1, { message: '最後のセルの入力欄が出ません' });
    await app.key('Escape');
  });

  it('（jade-rs）表: 見出しの最後のセルを変えずに Tab で列の外へ出ても、本文を書き換えない', async () => {
    const loose = '|名前|値|\n|-|-|\n|a|1|\n\n後ろ';
    await app.setDoc(loose, loose.length);
    await clickCell(0, 1);
    await app.waitFor((s) => s.editing?.cell?.focused, { message: 'セルの入力欄が出ません' });
    await app.key('Tab');
    await app.waitFor((s) => !s.editing?.cell, { message: '列の外へ出ません' });
    assert.equal(await app.doc(), X(loose, '（外した値）'));
    await app.type('備考');
    assert.equal(await app.doc(), loose.replace('|値|', '|値|備考'));
  });

  it('設定: 行番号の表示を切り替える', async () => {
    await app.setDoc('一\n二');
    const shown = async () => (await gutterGlyphs()).length > 0;
    assert.equal(await shown(), false, '設定を変える前から行番号が出ている');
    await app.key('Ctrl+,');
    await app.waitFor((s) => s.settings !== null, { message: '設定画面が開きません' });
    await app.click('#set-page-1');
    await revealSetting('lineNumbers');
    await app.click('#lineNumbers');
    await waitUntil(async () => X(await shown(), false), { message: '行番号が出ません' });
    await app.click('#lineNumbers');
    await waitUntil(async () => !(await shown()), { message: '行番号が消えません' });
    await app.key('Escape');
    await app.waitFor((s) => s.settings === null, { message: '設定画面が閉じません' });
  });

  // 本文の n 行目（1 から）の、見えている文字の左端から右端までマウスでドラッグする。選んだ文字を返す
  async function dragLine(n) {
    const text = await app.doc();
    const lines = text.split('\n');
    const start = lines.slice(0, n - 1).join('\n').length + (n > 1 ? 1 : 0);
    const a = await at(start);
    const b = await at(start + lines[n - 1].length);
    const x1 = a.x + 1;
    const x2 = b.x - 1;
    await app.mouse('down', x1, a.y);
    for (let i = 1; i <= 8; i++) await app.mouse('move', x1 + ((x2 - x1) * i) / 8, a.y, { button: 'left' });
    await app.mouse('up', x2, a.y);
    await sleep(150);
    return selected();
  }

  it(
    'ドラッグの選択: 記号を隠した行を選んでも、途中で文字がずれず、記号ごと選ばれる',
    async () => {
      await app.setDoc('先頭\n\n**太字**で始まる行\n\n## 見出しの行\n', 0);
      assert.equal(await dragLine(3), '**太字**で始まる行', '行の右端の手前まで引いても、最後の字が選ばれない');
      await app.setDoc('先頭\n\n**太字**で始まる行\n\n## 見出しの行\n', 0);
      assert.equal(await dragLine(5), '見出しの行', '見出しの行だけを選んだら、## は含めない（打ち直しても見出しのまま）');
    },
  );

  it('↑↓: 表を飛び越えずに中へ入り、記号の表示になる', async () => {
    await app.setDoc('上\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n\n下', 2);
    await waitUntil(() => app.shown('#jade-table-row-2'), { message: '表が出ない' });
    await app.key('Down');
    const line = await caretLine();
    const table = await app.shown('#jade-table-row-2');
    assert.deepEqual({ line, table }, { line: X(3, 99), table: false });
  });

  it('伏せ字: クリックだけではコピーせず、Ctrl+クリックでコピーする', async () => {
    const text = 'password: hunter2\n\n本文';
    await app.setDoc(text);
    await app.setClipboard('（空）');
    const p = await at(text.indexOf('hunter2') + 1);
    await app.clickAt(p.x + 2, p.y);
    await sleep(100);
    assert.equal(await app.clipboard(), '（空）', 'クリックだけでコピーした');
    await app.setDoc(text);
    const q = await at(text.indexOf('hunter2') + 1);
    await app.clickAt(q.x + 2, q.y, { mods: 'Ctrl' });
    await app.waitFor((s) => s.clipboard === X('hunter2', '（空）x'), { message: 'Ctrl+クリックでコピーされない' });
  });

  // 以前は、リストの中で字下げしたブロックだと 1 行目しかコピーされなかった（CodeText が行ごとに分かれるため）
  //   ``` 自体の字下げは、CommonMark どおり全行の頭から除く（中の字下げのずれは残す）
  it(
    'コードブロックのコピーボタン: 字下げしたブロックも、全行を CommonMark どおりの字下げでコピーする',
    async () => {
      const blocks = [
        { md: ['1. 起動', '', '    ```powershell', '    cd D:\\app', '    php spark serve', '    ```'], want: 'cd D:\\app\nphp spark serve', label: 'リストの中' },
        { md: ['```js', 'const a = 1;', 'const b = 2;', '```'], want: 'const a = 1;\nconst b = 2;', label: '字下げなし' },
        { md: [' ```', ' def f():', '     return 1', ' ```'], want: 'def f():\n    return 1', label: 'コンテナの外で字下げ' },
        { md: ['> ```', '> a', '>   b', '> ```'], want: 'a\n  b', label: '引用の中' },
        { md: ['- a', '    ```', '\tx', '      y', '    ```'], want: 'x\n  y', label: 'タブの字下げ' },
      ];
      const text = blocks.map((b) => b.md.join('\n')).join('\n\n') + '\n\n末尾';
      await app.setDoc(text, text.length);
      const buttons = await waitUntil(async () => {
        const els = (await app.elements('code-copy')).filter((e) => e.visible);
        return els.length === blocks.length ? els : null;
      }, { message: 'コピーボタンが出ない' });
      // ボタンの id は code-copy-<行の番号>。行の順に並べる
      const ids = buttons.map((e) => e.id).sort((a, b) => Number(a.split('-').pop()) - Number(b.split('-').pop()));
      for (const [i, b] of blocks.entries()) {
        await app.setClipboard('（空）');
        await app.click(`#${ids[i]}`);
        await app.waitFor((s) => s.clipboard !== '（空）', { message: `${b.label}: コピーされない` });
        assert.equal(await app.clipboard(), b.want, b.label);
      }
    },
  );

  it('文書内検索: リンクの URL の中・折りたたんだ見出しの中の一致も、画面に見える', async () => {
    const text = '先頭\n\n[リンク](https://a.example/doc) の行\n\n## 折る見出し\n\n折った中の ねらい の語\n\n## 次\n';
    await app.setDoc(text, 0);
    const head = text.indexOf('## 折る見出し') + '## 折る見出し'.length;
    await app.select(head, head);
    await app.key('Ctrl+Shift+[');
    await app.waitFor((s) => s.editing.hidden.length > 0, { message: '見出しを畳めない' });
    await app.select(0, 0);
    // 今の一致のある行が描かれていて（畳んだ中なら開いていて）、その行の画面の文字に一致の語が出ている
    const visibleHit = (q) => (s) => {
      const f = s.editing?.find;
      if (!f || f.current === null || f.count === 0) return false;
      const lineIx = s.doc.text.slice(0, s.doc.selection[1]).split('\n').length - 1;
      const l = s.editing.lines.find((l) => l.ix === lineIx);
      return !s.editing.hidden.includes(lineIx) && !!l && l.text.includes(q);
    };
    await app.key('Ctrl+F');
    await app.waitFor((s) => s.editing?.find?.focused, { message: '検索欄が開かない' });
    await app.type('example');
    await app.waitFor(visibleHit(X('example', 'exampleX')), { message: 'URL の中の一致が見えない' });
    await app.key('Ctrl+A');
    await app.type('ねらい');
    await app.waitFor(visibleHit('ねらい'), { message: '折りたたんだ中の一致が見えない' });
    await app.key('Escape');
  });

  it('見出しの文字の左端をクリックして Enter: 見出しの前に行が入り、見出しは壊れない', async () => {
    const text = '前の段落\n\n## 見出し\n\n本文';
    await app.setDoc(text, 0);
    const p = await at(text.indexOf('見出し'));
    await app.clickAt(p.x + 1, p.y);
    await sleep(150);
    await app.key('Enter');
    assert.equal(await app.doc(), X('前の段落\n\n\n## 見出し\n\n本文', '（外した値）'));
  });
});

// jade-rs で足したケース（Electron 版の editing.test.js に無い）。PageDown・PageUp は、CodeMirror の cursorPageDown/Up と同じく、
// カーソルを約 1 画面（見えている高さから 5px 引いた分）動かし、動いたカーソルが前と同じ画面の高さに来るまでだけ送る
// （@codemirror/commands 814〜832 行: scrollIntoView の y: "start"、yMargin は押す前のカーソルの上端）。
// 前は 1 画面の高さだけ送り、カーソルは行にそろえて動くので、押すたびにカーソルが少しずつ上へずれ、何回か押すと画面の外へ出た
describe('（jade-rs）PageDown・PageUp の送る量', () => {
  let app;
  const DOC = Array.from({ length: 400 }, (_, i) => `行 ${i}`).join('\n');
  before(async () => {
    app = await App.launch({ files: { '長い.md': DOC } });
    await app.openMemo('長い');
    await app.waitFor((s) => s.editing?.lines.length > 0, { message: '本文が描かれません' });
  });
  after(() => app?.kill());

  // カーソルの行（0 から）と、カーソルを描く所の上端（画面の位置）。カーソルの行を描いていなければ null
  async function caretNow() {
    const s = await app.state();
    const head = s.editing.selections[0][1];
    const p = await app.point(head);
    return p ? { line: s.doc.text.slice(0, head).split('\n').length - 1, top: p.y } : null;
  }
  const caret = () => waitUntil(caretNow, { message: 'カーソルの行が描かれない' });

  it('（jade-rs）押すたびに、カーソルは約 1 画面ずつ動き、画面の同じ高さにとどまる', async () => {
    // 先頭から 1 回送って、題の欄が見えない所から始める（題の欄の高さの分、1 回目だけ送る量が変わるため）
    await app.select(0, 0);
    await app.key('PageDown');
    await new Promise((r) => setTimeout(r, 200));
    const start = await caret();
    const lines = [start.line];
    for (const key of ['PageDown', 'PageDown', 'PageDown', 'PageDown', 'PageDown', 'PageUp', 'PageUp']) {
      await app.key(key);
      const now = await waitUntil(async () => {
        const c = await caretNow();
        return c && c.line !== lines[lines.length - 1] ? c : null;
      }, { message: `${key} でカーソルが動きません（カーソルが画面の外へ出たか、動かない）` });
      await new Promise((r) => setTimeout(r, 150));
      const c = await caret();
      lines.push(c.line);
      assert.ok(Math.abs(c.top - start.top) <= X(1, -1), `${key} の後、カーソルの画面の高さが変わった（前 ${start.top} / 後 ${c.top}。行 ${lines.join(' → ')}）`);
      assert.equal(c.line, now.line, `${key} の後、カーソルがさらに動いた`);
    }
    // 1 回で動く行の数は、見えている行の数（1 画面）くらい
    const steps = lines.slice(1).map((l, i) => Math.abs(l - lines[i]));
    const visible = (await app.state()).editing.lines.length;
    assert.ok(steps.every((n) => n >= visible - 4 && n <= visible), `1 回で動く行の数が 1 画面でない（${steps.join(', ')} 行。見えている行 ${visible}）`);
  });

  // 行き先の行は、カーソルが来てから記号を見せる（見出しの ##・太字の **・リンクの URL）。記号を見せて行の高さ・字の位置が
  // 変わっても、カーソルは押す前と同じ画面の高さに来る（送り直しは、記号を見せた後の配置で測る）
  it('（jade-rs）記号を隠した行（見出し・太字・リンク）へ降りても、カーソルは画面の同じ高さにとどまる', async () => {
    const rich = Array.from({ length: 300 }, (_, i) =>
      i % 3 === 0 ? `## 見出し ${i} と **太字** と [リンク](https://example.com/${'a'.repeat(30)})` : `本文 ${i} の **太字** と [[メモ${i}]] と [リンク](https://example.com/${'b'.repeat(40)}) の行`,
    ).join('\n');
    await app.setDoc(rich, 0);
    await app.key('PageDown');
    await new Promise((r) => setTimeout(r, 200));
    const start = await caret();
    let last = start.line;
    for (const key of ['PageDown', 'PageDown', 'PageDown', 'PageUp']) {
      await app.key(key);
      await waitUntil(async () => {
        const c = await caretNow();
        return c && c.line !== last ? c : null;
      }, { message: `${key} でカーソルが動きません（カーソルが画面の外へ出たか、動かない）` });
      await new Promise((r) => setTimeout(r, 200));
      const c = await caret();
      last = c.line;
      assert.ok(Math.abs(c.top - start.top) <= X(1, -1), `${key} の後、カーソルの画面の高さが変わった（前 ${start.top} / 後 ${c.top}。${c.line} 行目）`);
    }
  });

  // 無作為の操作が見つけた不具合（種 20261330。2026-12-03）を、決まったケースにしたもの。カーソルが画面の外（ホイールで流した後）の
  // PageDown・PageUp は、何コマか後でカーソルを動かしていたので、押した直後に打った字は動く前の位置に入り、続けて打った字は
  // 動いた後の位置に入った（字が違う所に入る）。CodeMirror 6 は命令の中でカーソルを動かし切る（@codemirror/view 3761 行の
  // moveVertically）ので、押した直後に打った字も、続けて打った字も、行き先に続けて入る。
  // 行き先は、カーソルから約 1 画面（CodeMirror 6 は、少し流した画面の外のカーソルからは、画面の中から押したときと同じ所へ動く。
  // cm-parity で測った）。画面の中から押したときと比べないのは、置いた直後・Ctrl+End の後の PageUp が 2 画面動く別の不具合
  // （main でも同じ。2026-12-03 に親へ知らせた）に当たるため
  const typedRightAfter = async (key, at, notches) => {
    await app.loadDoc(DOC);
    await app.select(at);
    await app.send('frame');
    await new Promise((r) => setTimeout(r, 300));
    const [w, h] = (await app.state()).viewport;
    await app.wheelAt(w * 0.65, h * 0.5, notches);
    await app.send('frame');
    assert.equal(await app.point(at), null, `ホイールで流しても、カーソル（${at}）が画面に残っている`);
    // 押した直後の選択を、待たずに読み、すぐに 2 回打つ（待つと、後のコマで動いたカーソルを読んでしまう）
    await app.key(key);
    const right = (await app.state()).editing.selections[0][1];
    await app.type('][(~');
    await app.type('|]!');
    const moved = Math.abs(DOC.slice(0, right).split('\n').length - DOC.slice(0, at).split('\n').length);
    return { right, moved, visible: (await app.state()).editing.lines.length, doc: await app.doc() };
  };

  for (const [key, from, notches] of [['PageDown', 0, 5], ['PageUp', '行 390', -10]]) {
    it(`（jade-rs）カーソルが画面の外でも、${key} の直後に打った字は、${key} の行き先に入る`, async () => {
      const { right, moved, visible, doc } = await typedRightAfter(key, from === 0 ? 0 : DOC.indexOf(from), notches);
      assert.ok(moved >= visible - 4 && moved <= visible + 4, `${key} の直後に、カーソルが約 1 画面先にない（${moved} 行。見えている行 ${visible}。後のコマで動いている）`);
      assert.equal(doc, X(DOC.slice(0, right) + '][(~|]!' + DOC.slice(right), '（外した値）'), `${key} の直後に打った字が、行き先（${right}）に続けて入らない`);
    });
  }
});

// jade-rs で足したケース（Electron 版の editing.test.js に無い）。折り返した行の End は、CodeMirror の cursorLineBoundaryForward と
// 同じく、段の最後の字の後ろ（折り返しの位置）へ動き、カーソルはその段の右端に描く。続けて打った字は、段の最後の字の後ろに入る。
// 前は、段の最後の字の前で止まっていた
describe('（jade-rs）折り返した行の End・Home', () => {
  let app;
  // 編集欄の幅で 3 段ほどに折り返す、空白の無い日本語の段落
  const PARA = 'あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをん'.repeat(3);
  before(async () => {
    app = await App.launch({ files: { '折り返し.md': `前\n\n${PARA}\n\n後` } });
    await app.openMemo('折り返し');
    await app.waitFor((s) => s.editing?.lines.length > 0, { message: '本文が描かれません' });
  });
  after(() => app?.kill());

  const start = '前\n\n'.length;
  const point = (pos) => waitUntil(() => app.area('core', 'point', { pos }), { message: `位置 ${pos} が描かれない` });
  const head = async () => (await app.state()).editing.selections[0][1];

  it('（jade-rs）End で段の最後の字の後ろへ動き、その段の右端に描く。打った字は段の最後の字の後ろに入り、Home で段の頭へ戻る', async () => {
    await app.setDoc(`前\n\n${PARA}\n\n後`, start);
    const top = (await point(start))[1];
    // 折り返しの位置（1 段目の最後の字の後ろ）。カーソルがそこにあると、ふだんは 2 段目の頭に描く（CodeMirror と同じ）ので、
    // 1 段目より下に描かれる最初の位置
    let wrap = start + 1;
    while ((await point(wrap))[1] <= top && wrap < start + PARA.length) wrap++;
    assert.ok(wrap < start + PARA.length, '段落が折り返していない');
    await app.key('End');
    await app.waitFor(async (s) => s.editing.selections[0][1] !== start, { message: 'End でカーソルが動きません' });
    assert.equal(await head(), X(wrap, wrap - 1), '段の最後の字の後ろ（折り返しの位置）へ動かない');
    const p = await point(await head());
    assert.equal(p[1], top, 'カーソルが 1 段目に描かれない');
    await app.keyText('X');
    assert.equal(await app.doc(), `前\n\n${PARA.slice(0, wrap - start)}X${PARA.slice(wrap - start)}\n\n後`, '打った字が、段の最後の字の後ろに入らない');
    await app.key('Backspace');
    await app.key('Home');
    assert.equal(await head(), start, 'Home で段の頭へ戻らない');
    // 2 段目の中から Home: 同じ折り返しの位置へ動き、カーソルは 2 段目の頭に描く
    await app.select(wrap + 3, wrap + 3);
    await app.key('Home');
    assert.equal(await head(), wrap, '2 段目の Home で段の頭へ動かない');
    assert.ok((await point(wrap))[1] > X(top, 1e9), '2 段目の Home の後、カーソルが 1 段目に描かれた');
    // 1 段目の右の余白をクリック: 段の最後の字の後ろに置き、1 段目の右端に描く（CodeMirror の posAtCoords は assoc -1 を返す）
    const line = (await app.state()).editing.lines.find((l) => l.ix === 2).rect;
    await app.clickAt(line[0] + line[2] - 2, top + 4);
    await app.waitFor((s) => s.editing.selections[0][1] === wrap, { message: '1 段目の右の余白をクリックしても、段の最後の字の後ろに置かれない' });
    assert.equal((await point(wrap))[1], X(top, -1), '1 段目の右の余白をクリックしたら、カーソルが 2 段目に描かれた');
  });

  it('（jade-rs）Shift+End は段の終わりまで選び、段の終わりからの → は 1 字進み、段の終わりの Backspace は段の最後の字を消す', async () => {
    const doc = `前\n\n${PARA}\n\n後`;
    await app.setDoc(doc, start);
    const top = (await point(start))[1];
    let wrap = start + 1;
    while ((await point(wrap))[1] <= top && wrap < start + PARA.length) wrap++;
    // Shift+End: 段の頭から段の終わり（折り返しの位置）まで選ぶ
    await app.key('Shift+End');
    await app.waitFor((s) => s.editing.selections[0][1] !== start, { message: 'Shift+End で選べません' });
    assert.deepEqual((await app.state()).editing.selections[0], [start, X(wrap, wrap - 1)], 'Shift+End で段の終わりまで選ばない');
    assert.equal((await point(wrap))[1], top, 'Shift+End の後、カーソルが 1 段目に描かれない');
    // 段の終わりから →: 1 字進み（@codemirror/view の moveVisually）、2 段目の 1 字目の後ろに描く
    await app.select(start, start);
    await app.key('End');
    await app.key('Right');
    assert.equal(await head(), X(wrap + 1, wrap), '段の終わりからの → で 1 字進まない');
    assert.ok((await point(wrap + 1))[1] > top, '→ の後、カーソルが 2 段目に描かれない');
    // 段の終わりで Backspace: 段の最後の字を消す
    await app.select(start, start);
    await app.key('End');
    await app.key('Backspace');
    assert.equal(await app.doc(), X(doc.slice(0, wrap - 1) + doc.slice(wrap), '（外した値）'), '段の終わりの Backspace で、段の最後の字が消えない');
  });

  // → で折り返しの位置へ着いたカーソルは前の段の終わりに、← で着いたカーソルは次の段の頭に描く（@codemirror/view の
  // moveVisually は、左から右の文の前向きの動きに assoc -1 を返す。dist/index.js 1334 行）
  it('（jade-rs）→・Shift+→ で折り返しの位置へ着いたら前の段の右端に、← で着いたら次の段の頭に描く', async () => {
    const doc = `前

${PARA}

後`;
    await app.setDoc(doc, start);
    const top = (await point(start))[1];
    let wrap = start + 1;
    while ((await point(wrap))[1] <= top && wrap < start + PARA.length) wrap++;
    for (const [from, key, rowName, onFirst] of [
      [wrap - 1, 'Right', '1 段目', true],
      [wrap - 1, 'Shift+Right', '1 段目', true],
      [wrap + 1, 'Left', '2 段目', false],
    ]) {
      await app.select(from, from);
      await app.key(key);
      await app.waitFor((s) => s.editing.selections[0][1] === wrap, { message: `${key} で折り返しの位置へ動きません` });
      const y = (await point(wrap))[1];
      assert.ok(onFirst ? y === X(top, -1) : y > X(top, 1e9), `${key} の後、カーソルが${rowName}に描かれない（${y}）`);
    }
  });

  // カーソルが複数あるときも、End で折り返しの位置へ動いたカーソルは、どれもその段の右端に描く（CodeMirror はカーソルごとに
  // assoc を持つ。前は主のカーソルだけを前の段に描き、ほかのカーソルは次の段の頭に描いていた）
  it('（jade-rs）カーソルが複数あっても、End で動いたカーソルはどれも段の右端に描く', async () => {
    const doc = `前\n\n${PARA}\n${PARA}`;
    const second = start + PARA.length + 1;
    await app.setDoc(doc, start);
    await app.area('editing', 'select_ranges', { ranges: [[start, start], [second, second]] });
    const tops = [(await point(start))[1], (await point(second))[1]];
    await app.key('End');
    const s = await app.waitFor((s) => s.editing.selections.length === 2 && s.editing.selections.every(([, h], i) => h !== [start, second][i]), { message: 'End で 2 つのカーソルが動きません' });
    for (const [i, [, h]] of s.editing.selections.entries()) {
      assert.ok(h < [start, second][i] + PARA.length, `${i + 1} つ目のカーソルが、折り返しの位置でなく行の終わりへ動いた`);
      assert.equal((await point(h))[1], X(tops[i], -1), `${i + 1} つ目のカーソルが、1 段目の右端に描かれない`);
    }
  });
});

// jade-rs で足したケース（Electron 版の editing.test.js に無い）。押した点のカーソルは、点に近い方の字の境目（CodeMirror の
// posAtCoords）。字の左半分なら字の前、右半分なら字の後ろ。行の最後の字でも同じ（レビュー 14 の 1: 上流の GPUI の
// closest_index_for_x は、行の最後の字の上では行の終わりを返し、最後の字の左半分を押すと字の後ろに来ていた）
describe('（jade-rs）押した点のカーソル', () => {
  let app;
  const PARA = 'あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをん'.repeat(3);
  const DOC = ['あいう', 'abc', 'x😀', '', PARA, 'abcdefghijklmn', 'あい', 'iiiiiiii', 'あい'].join('\n');
  before(async () => {
    app = await App.launch({ files: { 'クリック.md': DOC } });
    await app.openMemo('クリック');
    await app.waitFor((s) => s.editing?.lines.length > 0, { message: '本文が描かれません' });
  });
  after(() => app?.kill());

  const point = (pos) => waitUntil(() => app.area('core', 'point', { pos }), { message: `位置 ${pos} が描かれない` });
  const head = async () => (await app.state()).editing.selections[0][1];
  const lineStart = (ix) => DOC.split('\n').slice(0, ix).join('\n').length + (ix > 0 ? 1 : 0);
  // 位置 pos の字（a〜b）の横の割合 f の所を押して、カーソルの位置を返す
  async function clickIn(a, b, f) {
    const p = await point(a);
    const q = await point(b);
    assert.equal(q[1], p[1], `位置 ${a}〜${b} の字が 1 つの段に無い`);
    await app.select(DOC.length, DOC.length);
    await app.clickAt(p[0] + (q[0] - p[0]) * f, p[1] + p[2] / 2);
    await app.waitFor((s) => s.editing.selections[0][1] !== DOC.length, { message: '押してもカーソルが動きません' });
    return head();
  }

  it('（jade-rs）行の最後の字・頭の字・真ん中の字の、左半分は字の前、右半分は字の後ろ（全角・半角・絵文字）', async () => {
    await app.setDoc(DOC, DOC.length);
    const s0 = lineStart(0);
    assert.equal(await clickIn(s0 + 2, s0 + 3, 0.25), X(s0 + 2, s0 + 3), '「あいう」の「う」の左 1/4 で、字の前に来ない');
    assert.equal(await clickIn(s0 + 2, s0 + 3, 0.75), s0 + 3, '「う」の右 1/4');
    assert.equal(await clickIn(s0, s0 + 1, 0.25), s0, '「あ」の左 1/4');
    assert.equal(await clickIn(s0, s0 + 1, 0.75), s0 + 1, '「あ」の右 1/4');
    assert.equal(await clickIn(s0 + 1, s0 + 2, 0.25), s0 + 1, '「い」の左 1/4');
    assert.equal(await clickIn(s0 + 1, s0 + 2, 0.75), s0 + 2, '「い」の右 1/4');
    const s1 = lineStart(1);
    assert.equal(await clickIn(s1 + 2, s1 + 3, 0.25), s1 + 2, '「abc」の「c」の左 1/4');
    assert.equal(await clickIn(s1 + 2, s1 + 3, 0.75), s1 + 3, '「c」の右 1/4');
    // 行の終わりの絵文字（UTF-16 で 2 つ）
    const s2 = lineStart(2);
    assert.equal(await clickIn(s2 + 1, s2 + 3, 0.25), s2 + 1, '行の終わりの絵文字の左 1/4');
    assert.equal(await clickIn(s2 + 1, s2 + 3, 0.75), s2 + 3, '行の終わりの絵文字の右 1/4');
  });

  it('（jade-rs）空の行・行の右の余白・折り返した段の最後の字', async () => {
    await app.setDoc(DOC, DOC.length);
    // 空の行は、行の頭
    const s3 = lineStart(3);
    const p3 = await point(s3);
    await app.select(0, 0);
    await app.clickAt(p3[0] + 40, p3[1] + p3[2] / 2);
    await app.waitFor((s) => s.editing.selections[0][1] === s3, { message: '空の行を押しても、その行の頭に来ない' });
    // 行の右の余白は、行の終わり
    const s0 = lineStart(0);
    const p0 = await point(s0 + 3);
    await app.select(DOC.length, DOC.length);
    await app.clickAt(p0[0] + 60, p0[1] + p0[2] / 2);
    await app.waitFor((s) => s.editing.selections[0][1] === s0 + 3, { message: '行の右の余白を押しても、行の終わりに来ない' });
    // 折り返した段の最後の字の左 1/4 は、その字の前
    const s4 = lineStart(4);
    const top = (await point(s4))[1];
    let wrap = s4 + 1;
    while ((await point(wrap))[1] <= top && wrap < s4 + PARA.length) wrap++;
    const last = wrap - 1;
    const a = await point(last);
    const w = a[0] - (await point(last - 1))[0];
    await app.select(DOC.length, DOC.length);
    await app.clickAt(a[0] + w * 0.25, a[1] + a[2] / 2);
    await app.waitFor((s) => s.editing.selections[0][1] !== DOC.length, { message: '押してもカーソルが動きません' });
    assert.equal(await head(), X(last, -1), '折り返した段の最後の字の左 1/4 で、字の前に来ない');
  });

  it('（jade-rs）↑↓ で狙う横の位置が、行き先の行の最後の字の左半分に当たるとき、その字の前へ', async () => {
    await app.setDoc(DOC, DOC.length);
    // 「あい」の行（7 行目・9 行目）の「い」の左半分に x が来る、上の行の位置を探す
    for (const [upper, lower] of [[5, 6], [7, 8]]) {
      const u = lineStart(upper);
      const l = lineStart(lower);
      const i0 = (await point(l + 1))[0];
      const i1 = (await point(l + 2))[0];
      const len = DOC.split('\n')[upper].length;
      let col = -1;
      for (let c = 0; c <= len; c++) {
        const x = (await point(u + c))[0];
        if (x > i0 + 1 && x < (i0 + i1) / 2 - 1) {
          col = c;
          break;
        }
      }
      if (col < 0) continue;
      await app.select(u + col, u + col);
      await app.key('Down');
      assert.equal(await head(), X(l + 1, l + 2), `↓ で「い」の左半分に当たったのに、字の前に来ない（${upper + 1} 行目の ${col} 字目から）`);
      return;
    }
    assert.fail('↑↓ を試せる位置が無い（上の行の字の境目が、「い」の左半分に来ない）');
  });

  // 1 つの書記素が 2 つ以上の字形で描かれる字（国旗・結合の濁点など）でも、点に近い方の書記素の境目に置く（grapheme_hit.rs）
  it('（jade-rs）国旗・肌の色・ZWJ の家族・か＋結合の濁点・e＋結合のアクセントの、左 1/4 は字の前、右 3/4 は字の後ろ', async () => {
    const rows = ['x🇯🇵🇺🇸', 'a👍🏽', 'a👨‍👩‍👧', 'xがy', 'é'];
    const doc = rows.join('\n');
    const lineAt = (ix) => rows.slice(0, ix).join('\n').length + (ix > 0 ? 1 : 0);
    // 本文の位置 a〜b（UTF-16）の字の、横の割合 f の所を押した後のカーソル
    // （押す前のカーソルは本文の頭に置く。どのケースも、押した後に頭へは来ない）
    const press = async (a, b, f) => {
      await app.setDoc(doc, 0);
      const p = await point(a);
      const q = await point(b);
      await app.clickAt(p[0] + (q[0] - p[0]) * f, p[1] + p[2] / 2);
      await app.waitFor((s) => s.editing.selections[0][1] !== 0, { message: '押してもカーソルが動きません' });
      return head();
    };
    const cases = [
      // [行, 字の頭（行の中の UTF-16）, 字の終わり, 名前]
      [0, 5, 9, '行の終わりの国旗'],
      [0, 1, 5, '国旗が 2 つ続く行の途中の国旗'],
      [1, 1, 5, '肌の色の絵文字'],
      [2, 1, 9, 'ZWJ の家族'],
      [3, 1, 3, 'か＋結合の濁点'],
      [4, 0, 2, 'e＋結合のアクセント'],
    ];
    for (const [row, a, b, name] of cases) {
      const s = lineAt(row);
      assert.equal(await press(s + a, s + b, 0.25), s + a, `${name}の左 1/4 で、字の前に来ない`);
      assert.equal(await press(s + a, s + b, 0.75), X(s + b, s + a), `${name}の右 3/4 で、字の後ろに来ない`);
    }
  });
});
