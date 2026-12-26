// 動く画面の見た目を Rust 版に合わせる層のうち、CSS だけでは足りない所（site/demo/build.mjs が app/index.html に読ませる。defer）。

// コードブロックの色付け: Rust 版は、色を付ける所を自前の字句の分け方で決める（apps/jade-gpui/src/highlight.rs）。Electron 版の
//   CodeMirror の古いモード（@codemirror/legacy-modes）とは、色の付く所が違う（2026-12-08、サンプルの bash の行で、`-h`・`-U` は
//   Rust 版では地の字の色、`.sql.gz` の sql・gz はプロパティの色。動く画面はその逆だった）。サンプルの Vault のコードは bash だけ
//   なので、Shell の言語だけを Rust 版の分け方（highlight.rs の Scanner と SHELL）に替え、ほかの言語は Electron 版のまま
//   （.audit/demo-rust-look.md の残る差）。build.mjs が mdsyntax.js の末尾に足した行が、jadeLook.codeLanguages で言語の一覧を
//   入れ替える。この先に置くのは、画面のモジュール（app.js）より先に動かすため（defer のスクリプトは、app.js より前に書いてある）
(function () {
  'use strict';
  // highlight.rs 347 行の SHELL
  const KEYWORDS = new Set([
    'if', 'then', 'else', 'elif', 'fi', 'for', 'while', 'until', 'do', 'done', 'case', 'esac',
    'in', 'function', 'return', 'exit', 'local', 'export', 'readonly', 'declare', 'select',
    'time', 'break', 'continue', 'source', 'alias', 'unset', 'shift', 'trap', 'eval', 'exec',
    'set',
  ]);
  const ATOMS = new Set(['true', 'false']);
  // Rust の char::is_whitespace・is_alphabetic・is_alphanumeric（highlight.rs 1063〜1069 行）
  const SPACE = /\p{White_Space}/u;
  const IDENT_START = /[\p{Alphabetic}_]/u;
  const IDENT = /[\p{Alphabetic}\p{N}_]/u;
  const IDENT_RUN = /[\p{Alphabetic}\p{N}_]*/uy;
  const charAt = (s, i) => String.fromCodePoint(s.codePointAt(i));
  // i の前の 1 字（サロゲートの対は 1 字）
  function charBefore(s, i) {
    let j = i - 1;
    if (j > 0 && /[\uDC00-\uDFFF]/.test(s[j]) && /[\uD800-\uDBFF]/.test(s[j - 1])) j--;
    return charAt(s, j);
  }
  function identEnd(s, at) {
    IDENT_RUN.lastIndex = at;
    IDENT_RUN.exec(s);
    return IDENT_RUN.lastIndex;
  }
  // 数の終わり（highlight.rs 1076 行 number_end）: 英数字・.・_ の続く所まで。末尾の . は含めない
  function numberEnd(s, at) {
    let end = at;
    while (end < s.length && /[A-Za-z0-9._]/.test(s[end])) end++;
    return s[end - 1] === '.' ? end - 1 : end;
  }
  // 文字列の続き（highlight.rs 1306 行 string。" と ' は 1 行だけ、\ は次の 1 字を飛ばす）。閉じの後ろか行の終わりまで進める。
  //   行の終わりの \ は改行を飛ばすので、文字列は次の行へ続く。続くなら true
  function stringRest(stream, quote) {
    const s = stream.string;
    for (let i = stream.pos; i < s.length; ) {
      if (s[i] === '\\') {
        if (i + 1 >= s.length) {
          stream.pos = s.length;
          return true;
        }
        i += 2;
      } else if (s[i] === quote) {
        stream.pos = i + 1;
        return false;
      } else i++;
    }
    stream.pos = s.length;
    return false;
  }
  // CodeMirror の StreamParser。highlight.rs の Scanner は本文をまとめて読むが、SHELL の決まりは 1 行の中で閉じる（行をまたぐのは、
  //   行の終わりの \ で続く文字列だけ）ので、行ごとに読んでも同じ所に色が付く。違いは 1 つ: `${` の閉じの } が同じ行に無いとき、
  //   Rust 版は後ろの行の } まで（無ければ行の終わりまで）をまとめるが、ここでは行の終わりまで。
  //   返す名前は、Electron 版の色付け（livepreview.js 550 行の highlightStyle）で tok-keyword・tok-string・tok-comment・tok-number・
  //   tok-func・tok-prop になる名前
  const shellParser = {
    name: 'shell',
    startState: () => ({ line: -1, str: null }),
    // 空の行: 行の終わりの \ で続いていた文字列も、ここで切れる（Rust 版は、\ の直後の改行だけを飛ばし、次の改行で閉じる）
    blankLine(state) {
      state.line++;
      state.str = null;
    },
    token(stream, state) {
      if (stream.sol()) state.line++;
      const s = stream.string;
      if (state.str) {
        state.str = stringRest(stream, state.str) ? state.str : null;
        return 'string';
      }
      const start = stream.pos;
      const c = charAt(s, start);
      if (SPACE.test(c)) {
        stream.pos += c.length;
        return null;
      }
      // 前の字（コードの頭なら無し。行の頭なら改行）
      const prev = start > 0 ? charBefore(s, start) : state.line > 0 ? '\n' : null;
      // # のコメントは語の頭だけ（highlight.rs 1281〜1301 行。前が空白・; か、コードの頭）
      if (c === '#' && (prev === null || SPACE.test(prev) || prev === ';')) {
        stream.skipToEnd();
        return 'comment';
      }
      if (c === '"' || c === "'") {
        stream.pos = start + 1;
        state.str = stringRest(stream, c) ? c : null;
        return 'string';
      }
      // $名前・${…} はプロパティの色（highlight.rs 1176〜1203 行。$1・$@ などは $ を飛ばし、数は数の色）
      if (c === '$') {
        if (s[start + 1] === '{') {
          const close = s.indexOf('}', start);
          stream.pos = close < 0 ? s.length : close + 1;
          return 'propertyName';
        }
        if (start + 1 < s.length && IDENT_START.test(charAt(s, start + 1))) {
          stream.pos = identEnd(s, start + 1);
          return 'propertyName';
        }
      }
      // 数は、前の字が名前の字でないときだけ（highlight.rs 1241 行）
      if (/[0-9]/.test(c) && !(prev !== null && IDENT.test(prev))) {
        stream.pos = numberEnd(s, start);
        return 'number';
      }
      // 名前（highlight.rs 1387 行 word）: 予約語、true・false は数の色、後ろに ( があれば関数、. の後ろならプロパティ
      if (IDENT_START.test(c)) {
        const end = identEnd(s, start);
        stream.pos = end;
        const word = s.slice(start, end);
        if (KEYWORDS.has(word)) return 'keyword';
        if (ATOMS.has(word)) return 'number';
        if (/^[ \t]*\(/.test(s.slice(end))) return 'variableName.function';
        // コードの 2 字目より後ろの . の後ろ（highlight.rs 1434 行の self.s[..start].len() >= 2）
        if (prev === '.' && (state.line > 0 || start >= 2)) return 'propertyName';
        return null;
      }
      stream.pos = start + c.length;
      return null;
    },
  };
  window.jadeLook = {
    // Electron 版の言語の一覧から、Shell だけを差し替えた一覧を返す。束は LanguageDescription・LanguageSupport・StreamLanguage を
    //   export しないので、Electron 版の Shell の物から作り方をたどる
    codeLanguages(langs) {
      return langs.map((d) => {
        if (d.name !== 'Shell') return d;
        const StreamLanguage = d.support.language.constructor;
        return d.constructor.of({ name: d.name, alias: d.alias, support: new d.support.constructor(StreamLanguage.define(shellParser)) });
      });
    },
  };
})();

// 明暗（Rust 版の設定「明暗」。apps/jade-gpui/src/prefs.rs の Appearance）: テーマは Stone Light・Stone Dark の 2 つで、どちらを使うかをこれで
//   決める。設定の画面（下の「明暗」の欄）とコマンドパレット（build.mjs の appPalette）が使う。初めは、ページが渡したテーマの方
//   （shim.js の ?theme=）。選んだ値は、ほかの設定と同じく、このページの中だけに置く
(function () {
  'use strict';
  const system = matchMedia('(prefers-color-scheme: dark)');
  const themeOf = (key) => (key === 'light' || (key === 'system' && !system.matches) ? 'stone-light' : 'stone-dark');
  let appearance = new URLSearchParams(location.search).get('theme') === 'stone-light' ? 'light' : 'dark';
  const apply = async () => {
    const { setPref } = await import(new URL('prefs.js', document.baseURI).href);
    setPref('theme', themeOf(appearance));
  };
  const listeners = [];
  Object.assign(window.jadeLook, {
    APPEARANCES: [['system', 'システムに合わせる'], ['light', 'ライト'], ['dark', 'ダーク']],
    appearance: () => appearance,
    setAppearance(key) {
      appearance = key;
      listeners.forEach((f) => f());
      return apply();
    },
    onAppearance: (f) => listeners.push(f),
  });
  system.addEventListener('change', () => appearance === 'system' && apply());
})();

// 場所の行（パンくず）と探す窓: 場所の行（パンくず）と探す窓は、Rust 版では操作中のペインの本文の欄の一番上にある（apps/jade-gpui/src/app/titlebar.rs の
//   render_path_row・render_pane_palette）。Electron 版では一番上の段の真ん中（#cmd）。#cmd は元の場所（#titlebar の中）に置いたまま、
//   操作中のペインの枠（.content）の位置を :root の変数（--pane-fx・--pane-fy・--pane-fw）に書き、look.css がその位置へ重ねる。
//   DOM を動かさないのは、パレットのクリック・フォーカスの扱い（palette.js）と、クリックの伝わり方を変えないため
(function () {
  'use strict';
  const panes = document.getElementById('panes');
  const style = document.documentElement.style;
  let last = '';
  function place() {
    const box = (panes.querySelector(':scope > .pane.active > .content') || panes.querySelector(':scope > .pane > .content'))?.getBoundingClientRect();
    if (!box || !box.width) return;
    const key = `${box.left},${box.top},${box.width}`;
    if (key === last) return;
    last = key;
    style.setProperty('--pane-fx', box.left + 'px');
    style.setProperty('--pane-fy', box.top + 'px');
    style.setProperty('--pane-fw', box.width + 'px');
  }
  // 枠の大きさの変化（窓・サイドバーの幅・情報パネルの開閉）は ResizeObserver、ペインの出入り（分割）と操作中のペインの切り替えは
  //   MutationObserver で知る。ペインの中（本文）の class の変化は見ない（打つたびに呼ばれないように）
  const sizes = new ResizeObserver(place);
  const changes = new MutationObserver(watch);
  function watch() {
    sizes.disconnect();
    changes.disconnect();
    changes.observe(panes, { childList: true });
    for (const p of panes.querySelectorAll(':scope > .pane')) {
      changes.observe(p, { attributes: true, attributeFilter: ['class'] });
      sizes.observe(p.querySelector(':scope > .content'));
    }
    place();
  }
  // サイドバー・情報パネルの開閉は、動き（motion.css）の後に位置だけが変わることがあるので、body の class と動きの終わりでも測る
  new MutationObserver(place).observe(document.body, { attributes: true, attributeFilter: ['class'] });
  document.addEventListener('transitionend', place);
  addEventListener('resize', place);
  watch();

  // 入りきらないタブの「⋯」（apps/jade-gpui/src/app/panes.rs の render_tabs・menus.rs の more_entries）: タブの幅の上限を、並びの幅をタブの数で
  //   分けた幅（96〜240px）にし、それでも入りきらなければ、段の右に「⋯」を出す。押すとタブの一覧が開き、選ぶとそのタブへ移る。
  //   Rust 版は、窓がもっと狭いと閲覧専用・分割を閉じる・＋も「⋯」にたたむが、動く画面の幅（1128px）では起きないので、一覧だけを作る
  const TAB_MIN = 96, TAB_MAX = 240, TAB_GRIP = 56;
  function fitTabs(pane) {
    const bar = pane.querySelector('.topbar');
    const strip = bar.querySelector('.tabbar');
    let more = bar.querySelector('.demo-more');
    if (!more) {
      more = Object.assign(document.createElement('button'), { className: 'iconbtn demo-more', title: 'その他の操作', hidden: true });
      more.innerHTML = '<svg class="ico" width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><circle cx="3" cy="8" r="1.5"/><circle cx="8" cy="8" r="1.5"/><circle cx="13" cy="8" r="1.5"/></svg>';
      more.addEventListener('click', async (e) => {
        e.stopPropagation(); // 外を押したときに閉じる手（ctxmenu.js）が、開いた直後に閉じないように
        const { openContextMenu } = await import(new URL('ctxmenu.js', document.baseURI).href);
        const at = more.getBoundingClientRect();
        const items = [...strip.children].map((tab) => ({
          label: tab.querySelector('.name').textContent,
          icon: tab.classList.contains('on') ? 'check' : 'file',
          // 一覧を開いている間にタブが描き直されても、同じメモのタブを押す
          action: () => [...strip.children].find((t) => t.dataset.id === tab.dataset.id)?.click(),
        }));
        openContextMenu(items, at.left, at.bottom + 4);
      });
      (bar.querySelector('.btn-lock') ?? bar.lastElementChild).after(more);
    }
    const tabs = strip.children.length;
    const cs = getComputedStyle(bar);
    const others = [...bar.children].filter((el) => el !== strip && el !== more && !el.classList.contains('tb-spacer'));
    const outer = (el) => (el.offsetWidth ? el.offsetWidth + parseFloat(getComputedStyle(el).marginLeft) + parseFloat(getComputedStyle(el).marginRight) : 0);
    const room = bar.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight) - TAB_GRIP - others.reduce((w, el) => w + outer(el), 0);
    const crowded = tabs * TAB_MIN > room;
    more.hidden = !crowded;
    bar.toggleAttribute('data-tight', tabs * TAB_MAX > room);
    bar.style.setProperty('--tab-cap', `${Math.min(TAB_MAX, Math.max(TAB_MIN, (crowded ? room - 36 : room) / Math.max(1, tabs)))}px`);
  }
  const fitAllTabs = () => panes.querySelectorAll(':scope > .pane').forEach(fitTabs);
  const tabSizes = new ResizeObserver(fitAllTabs);
  const tabChanges = new MutationObserver(watchTabs);
  function watchTabs() {
    tabChanges.disconnect();
    tabSizes.disconnect();
    tabChanges.observe(panes, { childList: true });
    for (const bar of panes.querySelectorAll('.topbar')) {
      tabChanges.observe(bar.querySelector('.tabbar'), { childList: true });
      tabSizes.observe(bar);
    }
    fitAllTabs();
  }
  watchTabs();

  // サイドバーの行の高さ（--tree-row-h）。Rust 版（GPUI）は、行の高さを物理ピクセルに丸めて並べる
  //   （125% では 30 → 30.4。半分は上へ）。動く画面は、ホームページで Rust 版の絵（125% で撮る。site/shots-src/README.md）
  //   と入れ替えて見せるので、見る人の倍率ではなく、絵と同じ 125% で丸める（見る人の倍率で丸めると、100% では 30px になり、図 1 で
  //   絵から替わるときに、一覧の下の方の行が 5px 上へ動いた。2026-12-08）。CSS の round() は、0.8px のような刻みで半分を下へ丸める
  //   ことがある（2 進で割り切れない）ので、ここで数える
  const SHOT_SCALE = 1.25;
  const snap = (v) => Math.round(v * SHOT_SCALE) / SHOT_SCALE + 'px';
  style.setProperty('--tree-row-h', snap(30));

  // スクロールバーの幅（--doc-bar。重ねて出すブラウザーでは 0）。look.css の「本文のスクロールバー」が使う
  const probe = Object.assign(document.createElement('div'), { style: 'position:absolute;visibility:hidden;width:60px;height:60px;overflow-y:scroll' });
  document.body.append(probe);
  style.setProperty('--doc-bar', probe.offsetWidth - probe.clientWidth + 'px');
  probe.remove();

  // 起動したときのフォーカスは、Electron 版のまま本文に置く（前回のタブを開くときに本文へ移し、カーソルは本文の先頭）。ホームページの
  //   Rust 版の絵は、どれも起動して Ctrl+P で同じメモを開き直した所から撮る（site/shots-src/take.mjs。本文にフォーカスがあり、
  //   カーソルは本文の先頭）ので、その絵と同じになる。前は Rust 版の起動したままの所（検索欄）に移していて、図 1 で絵から動く画面に
  //   替わるときに、フォーカスが本文から検索欄へ動いて見えた（2026-12-08）

  // サイドバー: 検索の欄の下を 1 本の列にする（apps/jade-gpui/src/app/side_list.rs・side_panes.rs。2026-12-22 から）。Electron 版の 4 つの欄は、
  //   描く仕組み（list.js・tags.js）をそのまま使い、置き場所だけを列の中へ移す。形は look.css
  const byId = (id) => document.getElementById(id);
  const side = Object.assign(document.createElement('div'), { id: 'demo-side' });
  const folders = Object.assign(document.createElement('div'), { id: 'demo-folders' });
  folders.innerHTML = '<span class="fname">フォルダ</span><span class="sp"></span>';
  folders.append(byId('btn-sort'), byId('btn-new-folder'));
  byId('list').before(side);
  side.append(byId('btn-new-memo'), byId('statuspane'), byId('tagpane'), byId('favpane'), folders, byId('list'));
  // 見出しを押すと、出していないルートの行を押したことにする（開閉は list.js）
  folders.addEventListener('click', (e) => e.target.closest('button') || byId('list').querySelector(':scope > li.rootdir')?.click());
  // 検索欄に字を打ったら、列の先頭へ戻す（loading.rs の apply_search）
  byId('search').addEventListener('input', () => (side.scrollTop = 0));
  import(new URL('icons.js', document.baseURI).href).then(({ icon }) => {
    const add = (parent, name) => {
      parent.insertAdjacentHTML('afterbegin', icon(name, 15));
      parent.firstElementChild.classList.add('demo-nav-icon');
    };
    const newMemo = byId('btn-new-memo');
    newMemo.classList.remove('iconbtn');
    newMemo.textContent = '新規メモ';
    add(newMemo, 'plus');
    add(byId('statuspane'), 'status-active');
    add(byId('tagpane'), 'hash');
    add(byId('searchrow'), 'search');
    add(byId('cmd'), 'search');
    // 検索の行（sidebar.rs の search-open）: 押すと検索の窓を開く
    const open = Object.assign(document.createElement('button'), { id: 'demo-open-search', type: 'button', title: 'メモを名前と本文から探す（一覧を絞り込むのは Ctrl+Shift+F）' });
    open.innerHTML = `${icon('search', 15)}<span>検索</span><kbd>Ctrl+P</kbd>`;
    open.addEventListener('click', () => byId('cmd-crumb').click());
    byId('searchrow').append(open);
  });
  // 題の上の、メモのフォルダの行（titlebar.rs の render_path_row）: 操作中のペインのパンくず（nav.js の renderCrumb）から、ルートと
  //   メモの名前を除いて写す
  const crumb = byId('cmd-crumb');
  function showPath() {
    const pane = panes.querySelector(':scope > .pane.active') ?? panes.querySelector(':scope > .pane');
    const title = pane?.querySelector('.e-title');
    if (!title) return;
    let path = pane.querySelector('.demo-path');
    if (!path) {
      path = Object.assign(document.createElement('div'), { className: 'demo-path' });
      path.addEventListener('click', () => crumb.click());
      title.before(path);
    }
    const dirs = crumb.querySelector('.cur') ? [...crumb.querySelectorAll(':scope > span:not(.sep, .cur, .mark)')].map((s) => s.textContent) : [];
    const text = dirs.slice(1).join(' / ');
    if (path.textContent !== text) path.textContent = text;
  }
  new MutationObserver(showPath).observe(crumb, { childList: true });
  showPath();
  // 札の名前（tag_field.rs）: 「#」を付けない。コールアウトの印の種類
  new MutationObserver(() => {
    for (const chip of panes.querySelectorAll('.e-tags .tag-chip')) {
      const name = chip.firstChild;
      if (name?.nodeType === 3 && name.data.startsWith('#')) name.data = name.data.slice(1);
    }
  }).observe(panes, { childList: true, subtree: true });

  // タグは 8 個まで（絞り込み中のタグはいつも）出し、残りは「ほか N 個を表示」（side_list.rs の head_rows）。欄は描くたびに中身を
  //   入れ替えるので、描き直しのたびに隠し直す。タグの行・見出しを押したら、初めの数に畳み直す
  const TAGS_FIRST = 8;
  const tagBody = byId('tagpane-body');
  let allTags = false;
  function fewTags() {
    tagBody.querySelector('.demo-more-tags')?.remove();
    const rest = [...tagBody.querySelectorAll(':scope > .tag-row')].filter((row, i) => {
      row.hidden = !allTags && i >= TAGS_FIRST && !row.classList.contains('active');
      return row.hidden;
    });
    if (rest.length) {
      const more = Object.assign(document.createElement('div'), { className: 'demo-more-tags', textContent: `ほか ${rest.length} 個を表示` });
      more.addEventListener('click', (e) => {
        e.stopPropagation();
        allTags = true;
        fewTags();
      });
      tagBody.append(more);
    }
    tagRows.takeRecords(); // 今の書き換えで、もう 1 度呼ばれないように
  }
  const tagRows = new MutationObserver(fewTags);
  tagRows.observe(tagBody, { childList: true });
  const foldTags = (e) => {
    if (e.target.closest('.tag-row, #tagpane-head') && !e.target.closest('[data-tag-toggle]')) allTags = false;
  };
  for (const id of ['tagpane-body', 'tagpane-head']) byId(id).addEventListener('click', foldTags, true);

  // 検索の結果の印（look.css の「検索の結果のメモ」）: 検索している間は #list に demo-search、tag: の条件なら demo-tag-search を付け、
  //   メモの行に場所（フォルダ）を data-folder で持たせる。一覧は描き直すたびに中身を入れ替えるので、描き直しのたびに付ける
  const list = document.getElementById('list');
  function marks() {
    const q = search.value.trim();
    list.classList.toggle('demo-search', !!q);
    list.classList.toggle('demo-tag-search', /^(tag:|#)/.test(q));
    if (!q) return;
    for (const li of list.querySelectorAll(':scope > li.memo[title]')) li.dataset.folder = li.title.slice(0, li.title.lastIndexOf('/'));
  }
  new MutationObserver(marks).observe(list, { childList: true });

  // 情報パネルのバックリンクの抜粋: Rust 版は、行頭の記号（- * + > # と空白）を除いて出す（app/mod.rs の snippet）。Electron 版は
  //   行の前後の空白だけを除く（infopanel.js 84 行）。パネルは描き直すたびに中身を入れ替えるので、描き直しのたびに除く
  const panel = document.getElementById('infopanel-body');
  new MutationObserver(() => {
    for (const line of panel.querySelectorAll('.ip-bl-line')) {
      const text = line.textContent.replace(/^[-*+># ]+/, '').trim();
      if (text !== line.textContent) line.textContent = text;
    }
  }).observe(panel, { childList: true, subtree: true });

  // 図（Mermaid）: Rust 版は、図の種類を調べてから、字を 'Yu Gothic UI', 'Segoe UI', sans-serif にし、マインドマップ以外はラベルを
  //   SVG の字（htmlLabels: false）で描く（apps/jade-gpui/assets/webview/page.html 37・139 行）。Electron 版（mermaid.js 31 行）は
  //   fontFamily: 'inherit' と HTML のラベルで、字の幅が違うぶん、箱の大きさと並びが変わる。本体（vendor/mermaid.min.js。同じ 11.17.2）が
  //   window.mermaid に置かれた所で render を包み、描く前に Rust 版と同じ指定を重ねる（配色の指定は Electron 版のまま）
  const MERMAID_FONT = "'Yu Gothic UI', 'Segoe UI', sans-serif";
  // 図の色（page.html の themeVariables と同じ）
  const MERMAID_COLORS = {
    dark: { darkMode: true, background: '#191919', primaryColor: '#303030', primaryBorderColor: '#797979', primaryTextColor: '#efefef', lineColor: '#9c9c9c', secondaryColor: '#404040', tertiaryColor: '#252525', edgeLabelBackground: '#191919' },
    light: { background: '#ffffff', primaryColor: '#f3f3f3', primaryBorderColor: '#959595', primaryTextColor: '#191919', lineColor: '#666666', secondaryColor: '#e6e6e6', tertiaryColor: '#f9f9f9', edgeLabelBackground: '#ffffff' },
  };
  let mermaidLib;
  Object.defineProperty(window, 'mermaid', {
    configurable: true,
    get: () => mermaidLib,
    set(lib) {
      mermaidLib = lib;
      let config = {};
      const initialize = lib.initialize.bind(lib);
      const render = lib.render.bind(lib);
      lib.initialize = (c) => {
        config = c;
        initialize(c);
      };
      lib.render = async (id, code, ...rest) => {
        const { diagramType } = await lib.parse(code);
        const html = diagramType === 'mindmap';
        initialize({ ...config, theme: 'base', themeVariables: MERMAID_COLORS[document.documentElement.dataset.theme === 'stone-light' ? 'light' : 'dark'], fontFamily: MERMAID_FONT, htmlLabels: html, flowchart: { ...config.flowchart, htmlLabels: html } });
        return render(id, code, ...rest);
      };
    },
  });

  // 変数を入れてコピーの窓（editor/vars_dialog.rs）: ボタンの文言と、空の欄の案内（「名前 の値」）。欄は開くたびに作り直される（vars.js）
  document.getElementById('vars-cancel').textContent = 'やめる（Esc）';
  document.getElementById('vars-ok').textContent = 'コピー（Enter）';
  const fields = document.getElementById('vars-fields');
  new MutationObserver(() => {
    for (const row of fields.querySelectorAll('.set-row')) {
      const input = row.querySelector('input');
      if (input && !input.placeholder) input.placeholder = `${row.querySelector('label')?.textContent ?? ''} の値`;
    }
  }).observe(fields, { childList: true });

  // 設定の画面: Rust 版の設定の表（apps/jade-gpui/src/pref_items.rs・app/settings.rs）に合わせる。HTML に書いた行（外観・本文の
  //   ページ）は、ここで 1 度だけ直す。定義の一覧から作る欄（.pref-items）は、設定画面を開くたび・設定を変えるたびに作り直される
  //   （prefs.js 200 行の renderItems）ので、作り直しのたびに直す。Electron 版だけの「文字間」は look.css が隠す
  const dialog = document.getElementById('settings-dialog');
  const settingsRow = (id) => document.getElementById(id)?.closest('.set-row');
  const setText = (node, text) => node && node.textContent !== text && (node.textContent = text);
  const make = (tag, props) => Object.assign(document.createElement(tag), props);
  // 本文の「折り返し」は、Rust 版では「本文の領域」（pref_items.rs 238〜252 行。同じ設定 pageFit の、名前と文だけを変えた）
  const fit = settingsRow('pref-page-fit');
  setText(fit.firstElementChild, '本文の領域');
  setText(document.getElementById('pref-page-fit').nextSibling, '編集欄の幅いっぱいに使う');
  setText(fit.querySelector('.hint'), 'オフにすると、本文を上の「本文の幅」までに抑えて、真ん中に置きます');
  setText(document.getElementById('pref-format-bar').nextSibling, '本文の上に書式ツールバーを表示する');

  // 明暗（settings.rs の render_appearance_row）: テーマの表と形の欄（look.css が隠す）の代わりに、外観のページの初めに置く
  const { APPEARANCES } = window.jadeLook;
  const appearanceSelect = make('select', { id: 'demo-appearance' });
  appearanceSelect.append(...APPEARANCES.map(([key, name]) => new Option(name, key)));
  const appearanceRow = make('div', { className: 'set-row' });
  appearanceRow.append(
    make('label', { htmlFor: appearanceSelect.id, textContent: '明暗' }),
    appearanceSelect,
    make('span', { className: 'hint', textContent: '「システムに合わせる」は、Windows の明暗の設定に合わせて Stone Light と Stone Dark を切り替えます' }),
  );
  settingsRow('pref-shape').after(appearanceRow);
  const showAppearance = () => (appearanceSelect.value = window.jadeLook.appearance());
  appearanceSelect.addEventListener('change', () => window.jadeLook.setAppearance(appearanceSelect.value));
  window.jadeLook.onAppearance(showAppearance);
  showAppearance();

  // 項目名の横の ⓘ（詳しい説明）: Rust 版の文にする。'' は ⓘ を出さない（Rust 版は「ツリーに出す拡張子」に ⓘ が無い）。
  //   形は、Electron 版がほかの欄に付けた ⓘ（prefs.js 268 行の .pref-tip）を写す
  const TIPS = {
    startup: 'ようこそ画面にしても、未保存の下書きはタブに戻します（次の起動から効きます）',
    treeExts: '',
    updateDir: 'リリースを置いている共有フォルダです。起動したときに、新しい版があれば知らせます。\n空なら確認しません',
  };
  // 欄の右の説明: Rust 版の文（pref_items.rs 396〜419 行）
  const HINTS = {
    ignore: '1 行に 1 つ。* が使えます（閉じると読み直します）',
    treeExts: 'メモ以外のファイルもツリーに出します。空白・カンマで区切ります（閉じると読み直します）',
  };
  // 書き留め窓のキー（Rust 版だけ。pref_items.rs 464〜480 行）: 呼び出しのキーのすぐ下。ブラウザーでは、呼び出しのキーと同じく効かない
  const CAPTURE_KEYS = [['CommandOrControl+Shift+N', 'Ctrl+Shift+N'], ['CommandOrControl+Alt+N', 'Ctrl+Alt+N'], ['', '使わない']];
  const CAPTURE_TIP =
    '他のアプリの上に小さな窓を出して書き留めます（Ctrl+Enter で Vault の一番上のフォルダに新しいメモとして保存。もう一度押すと隠れます）。トレイのメニューの「書き留める」でも出せます';
  let capture = CAPTURE_KEYS[0][0]; // prefs.rs 551 行の DEFAULT_CAPTURE_HOTKEY
  function tipOf(text) {
    const tip = dialog.querySelector('.pref-tip')?.cloneNode(true);
    if (tip) tip.title = text;
    return tip;
  }
  function fixItems() {
    for (const [key, text] of Object.entries(TIPS)) {
      const label = dialog.querySelector(`label[for="pref-item-${key}"]`);
      const tip = label?.querySelector('.pref-tip');
      if (!label) continue;
      if (!text) tip?.remove();
      else if (tip) tip.title = text;
      else label.append(tipOf(text) ?? '');
    }
    for (const [key, text] of Object.entries(HINTS)) setText(settingsRow(`pref-item-${key}`)?.querySelector('.hint'), text);
    const ext = document.getElementById('pref-item-treeExts');
    if (ext) ext.placeholder = 'svg png pdf'; // pref_items.rs 415 行
    const hotkey = settingsRow('pref-item-hotkey');
    if (hotkey && !document.getElementById('demo-capture-hotkey')) {
      const select = make('select', { id: 'demo-capture-hotkey' });
      select.append(...CAPTURE_KEYS.map(([key, text]) => new Option(text, key, false, key === capture)));
      select.addEventListener('change', () => (capture = select.value));
      const label = make('label', { htmlFor: select.id, textContent: '書き留め窓のキー' });
      label.append(tipOf(CAPTURE_TIP) ?? '');
      const row = make('div', { className: 'set-row' });
      row.append(label, select);
      hotkey.after(row);
    }
    // スライダーの無い数の欄（自動保存の間隔）: Rust 版は、欄の左右に増減のボタン（settings.rs 1195〜1250 行）。押すと、刻みで動かし、
    //   範囲の端で止める（stepUp・stepDown）。欄の変更（change）として送るので、設定には Electron 版の欄と同じ道で入る
    for (const num of dialog.querySelectorAll('.pref-items .set-row > input.pref-num')) {
      const step = (text, up) => {
        const button = make('button', { type: 'button', textContent: text });
        button.addEventListener('click', () => {
          if (up) num.stepUp();
          else num.stepDown();
          num.dispatchEvent(new Event('change', { bubbles: true }));
        });
        return button;
      };
      const unit = num.nextElementSibling; // 単位（.pref-unit）
      const stepper = make('span', { className: 'demo-stepper' });
      num.before(stepper);
      stepper.append(step('−', false), num, step('＋', true), unit);
    }
    // 数の欄の字: Rust 版は、整数なら小数点を出さず、ほかは短い形にする（pref_items.rs 778 行の number_text。1.80 → 1.8）。
    //   Electron 版は、スライダーの欄を桁をそろえて書く（prefs.js 423 行の toFixed）。打っている途中の欄は書き換えない
    for (const num of dialog.querySelectorAll('input.pref-num')) {
      if (num === document.activeElement || num.value === '') continue;
      const text = String(Number(num.value));
      if (num.value !== text) num.value = text;
    }
  }
  // 作り直しは、箱の中身の入れ替え（innerHTML）なので、箱の子の出入りだけを見る（ここで足す行も箱の子なので、もう 1 度呼ばれるが、
  //   足した後は何も変えないので止まる）
  const items = new MutationObserver(fixItems);
  for (const box of dialog.querySelectorAll('.pref-items')) items.observe(box, { childList: true });
  fixItems();

  // 本文の表の列の幅（editor/render/table_view.rs の render_table_row、table.rs の col_bounds・fit_columns）: Rust 版は、列の幅を
  //   セルの Markdown の字の数から見積もる（全角 1em・半角 .6em。em は表の字の大きさ）。どのセルも 3em 以上、16 字以上のセルのある
  //   列は 12em 以上、見出しは折り返さない幅以上で、左右の余白 12px（値のコピーボタンのある列は右 64px）を足す。欄（右に「Markdown
  //   で編集」の 128px を空ける）に収まらなければ、最小の幅と見積もりの幅の間で縮める。Electron 版は、表を字の実際の幅で組む
  //   （auto の表。style.css 782〜783 行）ので、同じ表でも列が狭い（2026-12-08、サンプルの表で Rust 版 598px・動く画面 541px）。
  //   札（#タグ）の幅は、Rust 版は字体で測るが、ここでは描いた札の幅を使う
  const TABLE_LONG = 16; // table.rs 115 行 LONG_CELL
  const TABLE_COPY_PAD = 64; // table.rs 77 行 COPY_PAD
  const TABLE_ROUND_SLACK = 1; // table.rs の ROUND_SLACK
  const TABLE_PAD = 12; // table_view.rs の pad_x
  const TABLE_MD_SPACE = 128; // table_view.rs 10 行 MD_SPACE
  const LINE_PAD_L = 6; // style.rs 384 行（look.css の「本文の表」の左の余白）
  const LINE_PAD_R = 2; // style.rs 385 行
  const trimSpace = (s) => s.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '');
  // 字の幅の見積もり（em の 10 分の 1。table.rs 119 行 char_width）
  const charWidth = (ch) => (ch >= '\u{1f000}' && ch.length > 1 ? 14 : ch >= '\u1100' || /[WMm@%]/.test(ch) ? 10 : /[A-HK-Zw=+<>~&]/.test(ch) ? 8 : 6);
  const textWidth = (s) => [...s].reduce((w, ch) => w + charWidth(ch), 0);
  // 行の中のセルの文字（table.rs 165 行 split_cells: 先頭・末尾の | は区切り、\| は区切らない、前後の空白を除く）
  function splitCells(line) {
    let start = line.length - line.replace(/^\p{White_Space}+/u, '').length;
    let end = line.replace(/\p{White_Space}+$/u, '').length;
    if (line.startsWith('|', start)) start++;
    if (end > start && line[end - 1] === '|' && !line.slice(start, end).endsWith('\\|')) end--;
    const cells = [];
    let from = start;
    for (let i = start; i < end; ) {
      if (line[i] === '\\') i += 2;
      else if (line[i] === '|') {
        cells.push(trimSpace(line.slice(from, i)));
        from = ++i;
      } else i++;
    }
    cells.push(trimSpace(line.slice(from, Math.max(from, end))));
    return cells;
  }
  let cmModule = null; // 束（vendor/codemirror.js）。EditorView.findFromDOM で、表の元の行を読む
  async function fitTable(wrap) {
    const table = wrap.querySelector('table');
    const head = table?.rows[0];
    if (!head) return;
    tableSizes.observe(table);
    cmModule ??= await import(new URL('vendor/codemirror.js', document.baseURI).href);
    const view = cmModule.EditorView.findFromDOM(wrap);
    const pos = Number(head.cells[0]?.dataset.pos);
    if (!view || !Number.isFinite(pos) || !wrap.isConnected) return;
    // 表の行（見出し・区切り・データ）。区切りの行は数えない（table.rs 257 行）
    const doc = view.state.doc;
    const first = doc.lineAt(Math.min(pos, doc.length)).number;
    const lines = [];
    for (let n = first; n < first + table.rows.length + 1 && n <= doc.lines; n++) lines.push(doc.line(n).text);
    const cols = head.cells.length;
    const info = Array.from({ length: cols }, () => ({ width: 0, head: 0, long: false, copy: false, tag: 0 }));
    lines.forEach((line, k) => {
      if (k === 1) return;
      splitCells(line)
        .slice(0, cols)
        .forEach((text, c) => {
          const tags = table.rows[k === 0 ? 0 : k - 1]?.cells[c]?.querySelectorAll('.cm-tag') ?? [];
          const w = textWidth(text) + tags.length * 10; // table.rs 132 行 shown_width（札の左右の余白 1em）
          info[c].width = Math.max(info[c].width, w);
          info[c].long ||= [...text].length >= TABLE_LONG;
          for (const t of tags) info[c].tag = Math.max(info[c].tag, t.getBoundingClientRect().width);
          if (k === 0) info[c].head = w;
          else info[c].copy ||= c > 0 && text !== '';
        });
    });
    // table.rs 94 行 col_bounds
    const em = parseFloat(getComputedStyle(table).fontSize);
    const unit = em / 10;
    const natural = [];
    const min = [];
    for (const c of info) {
      const pads = TABLE_PAD + (c.copy && !c.long ? Math.max(TABLE_COPY_PAD, TABLE_PAD) : TABLE_PAD) + TABLE_ROUND_SLACK;
      const low = Math.max(3 * em, c.long ? 12 * em : 0, c.head * unit, c.tag) + pads;
      min.push(low);
      natural.push(Math.max(c.width * unit + pads, low));
    }
    // table.rs 56 行 fit_columns（欄の幅から左右の枠の線 2px を除いて配る）
    const sum = (a) => a.reduce((s, w) => s + w, 0);
    const avail = wrap.parentElement.clientWidth - LINE_PAD_L - LINE_PAD_R - 2;
    const wide = sum(min) > avail - TABLE_MD_SPACE;
    const room = wide ? avail : avail - TABLE_MD_SPACE;
    const k = sum(natural) <= room ? 1 : sum(min) >= room ? 0 : (room - sum(min)) / (sum(natural) - sum(min));
    const widths = natural.map((n, i) => min[i] + (n - min[i]) * k);
    const px = (w) => `${w.toFixed(3)}px`;
    table.style.tableLayout = 'fixed';
    table.style.width = px(sum(widths) + 2);
    [...head.cells].forEach((cell, i) => (cell.style.width = px(widths[i])));
  }
  // 表は、書き換えるたびに CodeMirror が作り直す（table.js の toDOM）ので、本文に入った表を組む。字の大きさを替えたときは、表の
  //   高さが変わるので、表の大きさの変化で組み直す（同じ幅なら何も変えないので、そこで止まる）。欄の幅が変わったときは、本文の
  //   大きさの変化で組み直す（収まらない表を縮めるため）
  const fitOne = (wrap) => fitTable(wrap).catch((e) => console.error('表の列の幅:', e));
  const fitAll = (root) => root.querySelectorAll('.cm-table-view').forEach(fitOne);
  const tableSizes = new ResizeObserver((entries) => {
    for (const { target } of entries) if (target.isConnected) fitOne(target.closest('.cm-table-view'));
  });
  const contentWidths = new WeakMap();
  const contentSizes = new ResizeObserver((entries) => {
    for (const { target, contentRect } of entries) {
      if (contentWidths.get(target) === contentRect.width) continue;
      contentWidths.set(target, contentRect.width);
      fitAll(target);
    }
  });
  new MutationObserver((records) => {
    for (const r of records) {
      for (const node of r.addedNodes) {
        if (node.nodeType !== 1) continue;
        if (node.classList.contains('cm-table-view')) fitOne(node);
        else fitAll(node);
        for (const content of node.classList.contains('cm-content') ? [node] : node.querySelectorAll('.cm-content')) contentSizes.observe(content);
      }
    }
  }).observe(panes, { childList: true, subtree: true });
  fitAll(panes);
  for (const content of panes.querySelectorAll('.cm-content')) contentSizes.observe(content);

  // 本文のカーソルの縦線の長さ: Rust 版は、カーソルを段の行の高さいっぱいに描く（editor/render.rs 2094〜2100 行。本文の行では
  //   28.8px）。CodeMirror は、字の高さで描く（vendor/codemirror.js の RectangleMarker.forRange。coordsAtPos の上と下）ので、本文の
  //   行では 21px になる（2026-12-08、ホームページの図 1 で、絵から動く画面に替わる時に、カーソルの長さだけが縮んで見えた。site-impl
  //   が見つけた）。CodeMirror がカーソルを描いたら、その段（カーソルの縦の真ん中のある行の、上下の余白を除いた所を、行の高さで
  //   区切った 1 つ）の上と高さに置き直す。CodeMirror は、自分の持つ値が変わらなければ描き直さない（LayerView.draw）ので、置き直した
  //   値は残る。フォーカスが無くて隠している時も置き直す（後でフォーカスが入っても、描き直しは来ないため）。画像などで段の高さが
  //   そろわない行は、CodeMirror のまま
  function fitCaret(layer, caret) {
    const top = parseFloat(caret.style.top);
    const height = parseFloat(caret.style.height);
    const content = layer.parentElement?.querySelector(':scope > .cm-content');
    if (!content || !Number.isFinite(top) || !Number.isFinite(height)) return;
    const base = layer.getBoundingClientRect().top;
    const line = lineAt(content, base + top + height / 2);
    if (!line) return;
    const cs = getComputedStyle(line);
    const lh = parseFloat(cs.lineHeight);
    if (!(lh > 0)) return;
    const box = line.getBoundingClientRect();
    const above = parseFloat(cs.paddingTop) + parseFloat(cs.borderTopWidth);
    const inner = box.height - above - parseFloat(cs.paddingBottom) - parseFloat(cs.borderBottomWidth);
    const rows = Math.round(inner / lh);
    if (rows < 1 || Math.abs(inner - rows * lh) > 1) return;
    const row = Math.min(rows - 1, Math.max(0, Math.floor((base + top + height / 2 - box.top - above) / lh)));
    const want = box.top + above + row * lh - base;
    // 置き直した値は、もう一度測っても同じになるので、自分の書き換えでもう一度呼ばれても、ここで止まる。CSS の長さは 6 桁に丸めて
    //   持つ（12345.67px は 12345.7px）ので、大きな値ではここを抜けて同じ値を書き直すが、文字列の変わらない書き込みは
    //   MutationObserver に記録を出さないので、回り続けない（2026-12-08、Edge で確かめた）
    if (Math.abs(want - top) < 0.01 && Math.abs(lh - height) < 0.01) return;
    caret.style.top = `${want}px`;
    caret.style.height = `${lh}px`;
  }
  // 本文（.cm-content）の子（行と、表などの部品。上から順に並ぶ）のうち、縦の位置 y を含む行（.cm-line）。無ければ null
  function lineAt(content, y) {
    const kids = content.children;
    let lo = 0;
    let hi = kids.length - 1;
    while (lo <= hi) {
      const m = (lo + hi) >> 1;
      const r = kids[m].getBoundingClientRect();
      if (y < r.top) hi = m - 1;
      else if (y >= r.bottom) lo = m + 1;
      else return kids[m].classList.contains('cm-line') ? kids[m] : null;
    }
    return null;
  }
  const fitCarets = (layer) => layer.querySelectorAll('.cm-cursor').forEach((c) => fitCaret(layer, c));
  // カーソルの層（.cm-cursorLayer）の中の変化（カーソルの出し入れと、style の書き換え）で置き直す
  const caretMoves = new MutationObserver((records) => {
    for (const layer of new Set(records.map((r) => r.target.closest?.('.cm-cursorLayer')))) if (layer) fitCarets(layer);
  });
  function watchCarets(root) {
    for (const layer of root.classList?.contains('cm-cursorLayer') ? [root] : root.querySelectorAll('.cm-cursorLayer')) {
      caretMoves.observe(layer, { childList: true, subtree: true, attributes: true, attributeFilter: ['style'] });
      fitCarets(layer);
    }
  }
  // 本文の欄は、メモを開くたび・ペインを分けるたびに作られる
  new MutationObserver((records) => {
    for (const r of records) for (const node of r.addedNodes) if (node.nodeType === 1) watchCarets(node);
  }).observe(panes, { childList: true, subtree: true });
  watchCarets(panes);
})();
