// 動く画面を、外のページ（ホームページ）から動かす窓口 window.jadeDemo。ページは中の部品の名前（セレクター）を知らずに、
// 名前の付いた操作だけで画面を動かす。site/demo/build.mjs が app/index.html に読ませる（defer。画面の組み立て app.js より先に動く）。
//   jadeDemo.ready           画面ができた（初めのメモを開き終えた）ら解決する Promise
//   jadeDemo.ops             run に渡せる操作の名前
//   jadeDemo.setTheme(名前)  テーマを替える（設定の画面で替えるのと同じ道）。名前は Rust 版のテーマ（light・dark・solarized-osaka・
//                            solarized-okinawa）。替え終わったら解決する。知らない名前と、動く画面では選べなくした帳面（ledger。
//                            見た目を Rust 版に合わせていない。build.mjs の HIDDEN_THEMES）は reject
//   jadeDemo.run(名前)       操作を 1 つ行い、その場面になったら解決する。初めの画面（読み込んだ直後か reset の後）から 1 手動かす前提。
//                            同じ操作を 2 度呼んでも、場面は同じ（開いている物を閉じない）。知らない名前・できなかったときは reject。
//                            動かす前に、フォーカスが動く画面の外にあれば、初めの画面と同じく本文に置く（下の startFocus）
//   jadeDemo.reset()         初めの画面に戻す。ページを読み直す（メモと状態はメモリの中だけなので、サンプルに戻る）。テーマは住所の
//                            ?theme= で引き継ぐ。呼んだ側は、枠（iframe）の load の後、新しい画面の jadeDemo.ready を待つ
//   jadeDemo.play(名前)      自動の再生（ホームページの FigureGuide.tsx）の 1 場面。run と同じ操作か、本文に字を打つ場面（type）を、
//                            フォーカスを取らずに行う（下の quietly）。見る人がもう触った（埋め込まれて、holdFocus が解けた）後は reject
//   jadeDemo.halt()          play の途中の、字を打つ場面を止める（外のページで再生を止めた時）
// 埋め込まれた時（iframe）は、見る人が触るまで、自分からフォーカスを取らない（下の holdFocus。読み直しの後も同じ）。
// 場面は、Rust 版の確かめ（site/demo/check/rust-scenes.mjs）と同じ手で作る。突き合わせの道具（check/look-check.mjs）もこの窓口で動かす。
//   埋め込んだ時の振る舞いは check/embed-check.mjs が確かめる
(function () {
  'use strict';
  const at = (rel) => new URL(rel, document.baseURI).href; // 画面（app/）から見た場所
  const $ = (q) => document.querySelector(q);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

  // 埋め込まれた時（ホームページの図の iframe）は、見る人が動く画面に触るまで、自分からフォーカスを取らない。取ると、外のページの
  //   フォーカスが iframe へ移り、スペースや矢印が動く画面に入る。外のページにフォーカスが無ければ、ページが図までスクロールする
  //   （2026-12-08、図 1 の外までスクロールしていた人が、起動の 0.9 秒で図 1 まで戻された。site/design/tools/livefocus.mjs が本番のページで測った）。
  //   起動の時のフォーカスは、Electron 版の本文へのフォーカス（editor.js 105 行の showEdit → focusEditor）と、検索欄の autofocus
  //   （index.html 46 行。../build.mjs が外して配る）。触るまでの focus() は何もせず、本文にフォーカスがあるように見せる（:root の
  //   data-demo-idle。本文のカーソルを描く。look.css）。見る人が押すか、Tab で入るか、外のページが run で動かしたら、ふつうに戻す
  const realFocus = HTMLElement.prototype.focus;
  const root = document.documentElement;
  if (window.top !== window) holdFocus();
  function holdFocus() {
    HTMLElement.prototype.focus = function (options) {
      // CodeMirror は、渡した { preventScroll } が読まれたかで、preventScroll の効くブラウザーかを決める。読まれないと、効かない
      //   ブラウザーと見て、後の focus でスクロールを止めずに、外のページをスクロールさせる。何もしないが、読みはする
      void options?.preventScroll;
    };
    root.dataset.demoIdle = '';
    // 押した（マウス・指）か、フォーカスが中の部品に入った（外のページから Tab で入ると、中の初めの部品に入る）
    addEventListener('pointerdown', wake, true);
    addEventListener('focusin', wake, true);
  }
  function wake() {
    if (!('demoIdle' in root.dataset)) return;
    HTMLElement.prototype.focus = realFocus;
    delete root.dataset.demoIdle;
    removeEventListener('pointerdown', wake, true);
    removeEventListener('focusin', wake, true);
  }

  // 場面は、初めの画面（Electron 版の起動のまま、本文にフォーカスがある。Rust 版の場面の絵も、本文にフォーカスがある所から撮る。
  //   site/shots-src/steps-fig*.txt）から 1 手動かして作る。外のページの「試す」を押すと、フォーカスは外のボタンにあり（埋め込まれて
  //   触る前なら、初めから無い）、本文にカーソルの無い場面になる（2026-12-08、情報パネルの場面）。そのときは、起動と同じ道
  //   （CodeMirror の focus。スクロールを止め、カーソルを選択の位置に置く）で本文に置いてから動かす
  async function startFocus() {
    if (document.hasFocus() && document.activeElement !== document.body) return;
    const editor = $('.pane.active .cm-content')?.closest('.cm-editor');
    if (!editor) return;
    const { EditorView } = await import(at('vendor/codemirror.js'));
    EditorView.findFromDOM(editor)?.focus();
  }

  // test が真になるまで待つ。待ちきれなければ、何を待っていたかを出して落ちる
  async function until(test, what, ms = 8000) {
    const end = Date.now() + ms;
    for (;;) {
      const v = test();
      if (v) return v;
      if (Date.now() > end) throw new Error(`jadeDemo: ${what}（${ms}ms）`);
      await sleep(40);
    }
  }
  // 描き終わるのを待つ（描き直しを 2 回はさむ）。隠れた枠では描き直しが来ないので、時間でも抜ける
  const frames = () => Promise.race([new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))), sleep(200)]);
  // 開閉の動き（motion.css。長いもので 0.25 秒ほど）が終わるまで待つ。時間がたっても終わりのある動きが残っていれば、終わるまで
  //   待つ（3 秒まで。点滅するカーソルのような終わりの無い動きは見ない）。頭の無いブラウザーは、描き直しがしばらく止まり、動きが途中の
  //   まま進まないことがある（2026-12-08、3 テーマを続けて回したとき、Dark で 1 度、探す窓の一覧を開く動きの最初の形（0.98 倍。
  //   motion.css 30 行の mo-pop-down）のまま測った）
  const settle = async (ms = 350) => {
    await sleep(ms);
    await frames();
    const running = document.getAnimations().filter((a) => a.playState === 'running' && Number.isFinite(a.effect?.getComputedTiming().endTime));
    if (!running.length) return;
    await Promise.race([Promise.all(running.map((a) => a.finished.catch(() => {}))), sleep(3000)]);
    await frames();
  };

  const ready = (async () => {
    await until(() => document.body && document.body.classList.contains('booted'), '画面の組み立てが終わらない', 20000);
    await until(() => $('.pane.active .cm-content'), '初めのメモが開かない', 20000);
    if (document.fonts) await document.fonts.ready;
    await settle(300);
  })();

  // 要素の真ん中（または指定の点）を、マウスで押したのと同じ順に押す（CodeMirror は mousedown でカーソルを置く）
  function press(el, x, y) {
    const b = el.getBoundingClientRect();
    const o = { bubbles: true, cancelable: true, view: window, clientX: x ?? b.left + b.width / 2, clientY: y ?? b.top + b.height / 2, button: 0, buttons: 1, detail: 1 };
    el.dispatchEvent(new MouseEvent('mousedown', o));
    o.buttons = 0;
    el.dispatchEvent(new MouseEvent('mouseup', o));
    el.dispatchEvent(new MouseEvent('click', o));
  }
  const isOpen = (id) => !!$(`#${id}[open]`);

  // 埋め込まれて、見る人がまだ触っていないか（holdFocus の間）
  const idle = () => 'demoIdle' in root.dataset;

  // 自動の再生の場面を、外のページのフォーカスを取らずに行う。触る前の focus() は holdFocus が止めるが、showModal は
  //   focus() を通らずに、窓の中の部品（autofocus か初めの部品。無ければ窓そのもの）へフォーカスを置く。置かれると、外のページの
  //   フォーカスが iframe へ移り、focusin で wake も起きる（2026-12-12、設定と変数付きコピーの窓で、外のフォーカスが iframe へ移った）。
  //   開く間だけ窓を inert にすると、置く先が無くなって、どこにもフォーカスを置かない（窓は開く）
  async function quietly(fn) {
    const real = HTMLDialogElement.prototype.showModal;
    HTMLDialogElement.prototype.showModal = function () {
      const was = this.inert;
      this.inert = true;
      try {
        real.call(this);
      } finally {
        this.inert = was;
      }
    };
    try {
      await fn();
    } finally {
      HTMLDialogElement.prototype.showModal = real;
    }
  }

  // 本文の CodeMirror の EditorView
  async function editorView() {
    const editor = $('.pane.active .cm-content')?.closest('.cm-editor');
    if (!editor) throw new Error('jadeDemo: 本文の欄が無い');
    const { EditorView } = await import(at('vendor/codemirror.js'));
    const view = EditorView.findFromDOM(editor);
    if (!view) throw new Error('jadeDemo: 本文の EditorView が無い');
    return view;
  }

  // 字を打つ場面: 初めのメモのチェックリストの後ろに、見出しとチェックリストの行を 1 字ずつ打つ。打つのは CodeMirror の変更
  //   （キーを送らないので、フォーカスは要らない）。見出しの行は、改行して次の行へ移ると、記号（## ）が消えて見出しの見た目になる。
  //   halt() か、見る人が触った（wake）ら、そこで止める
  const TYPE_AFTER = '中身を確かめる';
  const TYPE_TEXT = '\n\n## 戻せるかの確かめ\n\n- [ ] 月に 1 回、**検証の環境**に戻す';
  let halted = 0;
  async function typeScene() {
    const view = await editorView();
    const at0 = view.state.doc.toString().indexOf(TYPE_AFTER);
    if (at0 < 0) throw new Error(`jadeDemo: 本文に「${TYPE_AFTER}」が無い`);
    const h = halted;
    let pos = at0 + TYPE_AFTER.length;
    view.dispatch({ selection: { anchor: pos } });
    await sleep(500);
    for (const ch of TYPE_TEXT) {
      if (h !== halted || (window.top !== window && !idle())) return;
      view.dispatch({ changes: { from: pos, insert: ch }, selection: { anchor: pos + ch.length }, userEvent: 'input.type' });
      pos += ch.length;
      // 改行の後は少し長く待つ（見出しの行が見た目に替わる所を見せる）
      await sleep(ch === '\n' ? 420 : 85);
    }
  }

  const OPS = {
    // 本文にカーソルを入れる: 見出し「手順」の「手」の右半分を押す（Rust 版の手は「## 手順」の「手」の後ろにカーソルを置く）。
    //   カーソルのある行だけ、元の Markdown の字（## ）に戻る。quiet（自動の再生）の時は、フォーカスを取らないので、本文の欄にフォーカスが
    //   入るのは待たない（カーソルは、holdFocus の間の印 data-demo-idle で描く）
    async cursor(quiet = false) {
      const line = [...document.querySelectorAll('.pane.active .cm-line.cm-h2')].find((l) => l.textContent.includes('手順'));
      if (!line) throw new Error('jadeDemo: 見出し「手順」の行が無い');
      const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
      let node;
      while ((node = walker.nextNode()) && !node.data.includes('手'));
      if (!node) throw new Error('jadeDemo: 見出しに「手」の字が無い');
      const r = document.createRange();
      const i = node.data.indexOf('手');
      r.setStart(node, i);
      r.setEnd(node, i + 1);
      const g = r.getBoundingClientRect();
      press(line, g.right - 2, g.top + g.height / 2);
      // 本文の欄にフォーカスが移り、見出しの行が元の字（## 手順）に戻るまで待つ。CodeMirror の「フォーカスあり」の印（.cm-focused）は
      //   待たない: 画面の窓が前に無いと（document.hasFocus() が false。ホームページで枠の外を押した後など）、本文にフォーカスがあっても
      //   付かない（2026-12-08、アプリの画面の中のブラウザーで落ちた。check/look-check.mjs の --unfocused で確かめる）
      await until(
        () => (quiet || document.activeElement === $('.pane.active .cm-content')) && [...document.querySelectorAll('.pane.active .cm-line.cm-h2')].some((l) => l.textContent.startsWith('## 手順')),
        '本文にカーソルが入らない',
      );
    },
    // 情報パネルを開く。パネルは、窓の右の外から滑り込む（margin-right の動き 0.18 秒。motion.css）ので、class が替わった時点では
    //   まだ窓の外にある。窓の中に収まるまで待つ（2026-12-08、3 テーマを続けて回したとき、Dark で 1 度、パネルが窓の外のまま測られた）
    async panel() {
      if (document.body.classList.contains('info-collapsed')) $('#btn-info').click();
      await until(() => {
        if (document.body.classList.contains('info-collapsed')) return false;
        const box = $('#infopanel').getBoundingClientRect();
        return box.width > 100 && box.right <= innerWidth + 0.5;
      }, '情報パネルが開かない');
    },
    // 探す窓（Ctrl+P）を開いて「手順」と打つ
    async find() {
      if ($('#cmd-input').hidden) $('#cmd-crumb').click();
      const input = await until(() => !$('#cmd-input').hidden && $('#cmd-input'), '探す窓が開かない');
      input.value = '手順';
      input.dispatchEvent(new Event('input', { bubbles: true }));
      await until(() => $('#cmd-list li:not(.hint):not(.none)'), '探す窓に候補が出ない');
    },
    // 図のあるメモ（デプロイの流れ）を、一覧の行を押して開く。図（Mermaid）と数式を描き終えるのを待つ
    async diagram() {
      const title = () => $('.pane.active .edit:not([hidden]) .e-title')?.value;
      if (title() !== 'デプロイの流れ') {
        // 木の行は、title に「フォルダ/名前」（拡張子なし）を持つ（list.js）
        const row = $('#list li.memo[title="Vault/dev/デプロイの流れ"]');
        if (!row) throw new Error('jadeDemo: 一覧に「デプロイの流れ」の行が無い');
        (row.querySelector('.t') || row).click();
      }
      await until(() => title() === 'デプロイの流れ', '「デプロイの流れ」が開かない');
      await until(() => $('.pane.active .cm-mermaid svg'), '図を描かない', 15000);
    },
    // タグの欄の「infra」を押して、一覧を tag:infra で絞る。タグの行はフォーカスを取らないので、マウスで押すと、本文のフォーカスは
    //   外れる（Rust 版も、本文の外へ移る。E2E の focus が other）。click() はフォーカスを動かさないので、先に外す
    async tag() {
      if ($('#search').value !== 'tag:infra') {
        const row = $('#tagpane-body .tag-row[data-tag="infra"]');
        if (!row) throw new Error('jadeDemo: タグの欄に「infra」の行が無い');
        document.activeElement?.blur();
        row.click();
      }
      await until(() => $('#search').value === 'tag:infra', '検索の欄が tag:infra にならない');
    },
    // 設定の画面を開く。開くと「閉じる」にフォーカスが入る（index.html の autofocus）。歯車をマウスで押したときと同じく、フォーカスの
    //   印（:focus-visible）は出さない（Rust 版は、キーで開いたときだけ出す。apps/jade-gpui/src/app/settings.rs 203 行）。
    //   ここから click() で開くと、Chromium は前のフォーカス（検索の欄）を引き継いで印を出すので、印なしで入れ直す
    //   （focusVisible を知らないブラウザーでは、印が出たままになる）
    async settings() {
      if (!isOpen('settings-dialog')) $('#btn-settings').click();
      await until(() => isOpen('settings-dialog'), '設定の画面が開かない');
      const close = $('#settings-close');
      if (document.activeElement === close && close.matches(':focus-visible')) {
        close.blur(); // 入っている物に focus() を呼んでも何も起きないので、一度外す
        close.focus({ focusVisible: false });
      }
    },
    // 変数付きコピーの窓: 変数のあるコードブロックのコピーのボタンを押す
    async vars() {
      if (!isOpen('vars-dialog')) {
        const btn = $('.pane.active .cm-copy');
        if (!btn) throw new Error('jadeDemo: コードブロックのコピーのボタンが無い');
        btn.click();
      }
      await until(() => isOpen('vars-dialog'), '変数付きコピーの窓が開かない');
    },
  };

  window.jadeDemo = {
    ready,
    ops: Object.keys(OPS),
    async setTheme(name) {
      await ready;
      const { THEMES } = await import(at('themelist.js'));
      // THEMES は、build.mjs が Rust 版の並びにそろえ、選べなくしたテーマ（HIDDEN_THEMES）を外した一覧
      if (!THEMES.some((t) => t.key === name)) throw new Error(`jadeDemo: 選べないテーマ「${name}」（選べるのは ${THEMES.map((t) => t.key).join('・')}）`);
      const { setPref } = await import(at('prefs.js'));
      setPref('theme', name);
      // 読み直し（reset）でも同じテーマで始まるように、住所の ?theme= も替える（代役 shim.js が初めの状態に使う）
      const u = new URL(location.href);
      u.searchParams.set('theme', name);
      history.replaceState(history.state, '', u);
      await until(() => document.documentElement.dataset.theme === name, `テーマが「${name}」に替わらない`);
      await settle(100);
    },
    async run(name) {
      if (!Object.hasOwn(OPS, name)) throw new Error(`jadeDemo: 知らない操作「${name}」（${Object.keys(OPS).join('・')}）`);
      await ready;
      wake();
      await startFocus();
      await OPS[name]();
      await settle();
    },
    reset() {
      location.reload();
    },
    async play(name) {
      if (name !== 'type' && !Object.hasOwn(OPS, name)) throw new Error(`jadeDemo: 知らない場面「${name}」（type・${Object.keys(OPS).join('・')}）`);
      await ready;
      // 見る人が触った後は、自動では動かさない（外のページも止めているはずだが、ここでも断る）
      if (window.top !== window && !idle()) throw new Error('jadeDemo: 見る人が触ったので、自動の再生はしない');
      await quietly(name === 'type' ? typeScene : () => OPS[name](true));
      await settle();
    },
    halt() {
      halted++;
    },
  };
})();
