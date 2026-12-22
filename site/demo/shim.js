// ブラウザーの中で Jade の画面を動かすための、メイン側の代役（Electron 版の preload.js が出す window.api と同じ名前）。
//   メモはこのページのメモリの中だけに置く。ファイル・設定・クリップボード以外の OS の機能には触らない。
//   ページを読み直すと、サンプルの Vault に戻る。
//   形は Electron 版の main/vault.js に合わせる（parseFile・buildFile・readMemo・saveMemo・loadCached・loadRoot の戻り値）。
(function () {
  'use strict';
  const ROOT = 'Vault';
  const files = new Map(); // 仮想パス（Vault/フォルダ/名前.md）→ { text, updated }
  const dirs = new Set(); // 空のフォルダも覚える（ルート自身は入れない）

  // ---- frontmatter（main/vault.js 105〜135 行と同じ読み方・書き方）----
  const RAW_KEY = '#raw';
  function parseFile(text) {
    const m = text.match(/^---\n([\s\S]*?)\n---\n?/);
    if (!m) return { meta: {}, body: text };
    const meta = { [RAW_KEY]: m[1] };
    let listKey = null;
    for (const line of m[1].split('\n')) {
      const kv = line.match(/^([\w-]+):\s*(.*)$/);
      const item = line.match(/^\s+-\s*(.*)$/);
      if (kv) {
        meta[kv[1]] = kv[2].trim();
        listKey = kv[2].trim() ? null : kv[1];
      } else if (item && listKey) {
        const v = item[1].trim().replace(/^["']|["']$/g, '');
        meta[listKey] = meta[listKey] ? `${meta[listKey]}, ${v}` : v;
      }
    }
    return { meta, body: text.slice(m[0].length) };
  }
  function buildFile(meta, body) {
    if (typeof meta[RAW_KEY] === 'string') return `---\n${meta[RAW_KEY]}\n---\n` + body;
    const lines = Object.entries(meta)
      .filter(([, v]) => v !== '' && v != null)
      .map(([k, v]) => `${k}: ${String(v).replace(/\n/g, ' ')}`);
    return (lines.length ? `---\n${lines.join('\n')}\n---\n` : '') + body;
  }

  const parentOf = (vpath) => vpath.slice(0, vpath.lastIndexOf('/'));
  const isUnder = (vpath, dir) => vpath === dir || vpath.startsWith(dir + '/');
  function addDirs(folder) {
    const parts = folder.split('/');
    for (let i = 2; i <= parts.length; i++) dirs.add(parts.slice(0, i).join('/'));
  }
  function memoOf(vpath) {
    const f = files.get(vpath);
    const { meta, body } = parseFile(f.text);
    const name = vpath.slice(vpath.lastIndexOf('/') + 1);
    return { file: vpath, folder: parentOf(vpath), title: name.replace(/\.[^.]+$/, ''), body, meta, updated: f.updated, broken: false };
  }

  // サンプルの Vault を 1 回だけ読む
  let ready = null;
  function loadVault() {
    ready ??= fetch('../vault.json') // demo/app/index.html から見た場所
      .then((r) => {
        if (!r.ok) throw new Error('サンプルの Vault を読めませんでした（' + r.status + '）');
        return r.json();
      })
      .then((v) => {
        let t = Date.now() - v.files.length * 60000; // 更新日時は、1 件ごとに 1 分ずらす（並びが決まるように）
        for (const f of v.files) {
          const vpath = `${ROOT}/${f.path}`;
          files.set(vpath, { text: f.text, updated: (t += 60000) });
          addDirs(parentOf(vpath));
        }
      });
    return ready;
  }

  // ---- 画面の状態（設定・開いているタブ・下書きなど）。メモと同じく、このページのメモリの中だけに置く ----
  //   読み直すと、メモがサンプルに戻るのに合わせて、状態も初めに戻る
  //   （状態だけを残すと、戻ったメモに対して「前回の未保存の編集内容を復元しました」と出る）
  const params = new URLSearchParams(location.search);
  let stateText = null;

  // 初めの状態: メモを 1 つ開いておく。テーマは、ページから渡された名前（?theme=。Rust 版のテーマの名前）にする。
  //   知らない名前は、設定の読み込み（prefs.js）が既定の stone-dark に戻す
  const FIRST_MEMO = ROOT + '/infra/runbook/DB のバックアップ手順.md';
  function firstState() {
    const theme = params.get('theme') || 'stone-dark';
    // ステータスとタグは、Rust 版と同じく畳んで始める
    return { prefs: { theme }, statusPaneOpen: false, tagPaneOpen: false, panes: [{ tabs: [FIRST_MEMO], active: FIRST_MEMO, pinned: [], locked: [] }], activePane: 0 };
  }

  const api = {
    async load() {
      await loadVault();
      return { roots: [{ name: ROOT, dir: 'D:\\Vault', box: false }], memos: [...files.keys()].map(memoOf), dirs: [...dirs].sort(), uncached: [] };
    },
    async loadRoot(name) {
      await loadVault();
      return { root: name, dirs: [...dirs].sort(), changed: [], removed: [], dirsChanged: false, others: undefined };
    },
    async rescan() {},
    async extCandidates() {
      return [];
    },
    async saveMemo(from, to, memo) {
      const text = buildFile(memo.meta || {}, memo.body);
      const same = from && from.toLowerCase() === to.toLowerCase();
      if (!same && files.has(to)) throw new Error('同じ名前のファイルがあります: ' + to);
      if (from && from !== to) files.delete(from);
      const updated = Date.now();
      files.set(to, { text, updated });
      addDirs(parentOf(to));
      return { file: to, updated };
    },
    async trash(vpath) {
      if (files.has(vpath)) {
        files.delete(vpath);
        return { bom: false, crlf: false };
      }
      for (const k of [...files.keys()]) if (isUnder(k, vpath)) files.delete(k);
      for (const d of [...dirs]) if (isUnder(d, vpath)) dirs.delete(d);
      return null;
    },
    async makeDir(vpath) {
      addDirs(vpath);
    },
    async renameDir(from, to) {
      if (from.toLowerCase() !== to.toLowerCase() && dirs.has(to)) throw new Error('同じ名前のフォルダがあります: ' + to);
      for (const [k, v] of [...files]) {
        if (!isUnder(k, from)) continue;
        files.delete(k);
        files.set(to + k.slice(from.length), v);
      }
      for (const d of [...dirs]) {
        if (!isUnder(d, from)) continue;
        dirs.delete(d);
        dirs.add(to + d.slice(from.length));
      }
    },
    async historyList() {
      return [];
    },
    async historyRead() {
      return '';
    },
    async helpText() {
      const r = await fetch('help.md');
      if (!r.ok) throw new Error('ヘルプを読めませんでした（' + r.status + '）');
      return r.text();
    },
    copy: (text) => navigator.clipboard.writeText(text),
    async copyPath(vpath) {
      const p = 'D:\\' + vpath.replace(/\//g, '\\');
      await navigator.clipboard.writeText(p);
      return p;
    },
    loadState: () => (stateText ? JSON.parse(stateText) : firstState()),
    saveState(obj) {
      stateText = JSON.stringify(obj);
      return true;
    },
    stateLogging: false,
    recordError: (entry) => console.error('jade:', entry),
    async pendingErrors() {
      return { count: 0, last: null };
    },
    async checkUpdate() {
      return { current: '' };
    },
    async setWindowBehavior() {
      return { ok: true };
    },
    async winIsMaximized() {
      return false;
    },
    async dataDir() {
      return '';
    },
    pathOf: () => '',
  };

  // ブラウザーではできないこと（OS の窓・フォルダ選び・ファイルへの出力・印刷など）。
  //   on… は通知の登録なので、何も届かない。pick… は「選ばなかった」。ほかは null を返し、1 回だけコンソールに書く
  const told = new Set();
  window.api = new Proxy(api, {
    get(target, name) {
      if (name in target || typeof name !== 'string') return target[name];
      if (name.startsWith('on') || name.startsWith('win') || name === 'setWindowTheme') return () => {};
      return async () => {
        if (!told.has(name)) {
          told.add(name);
          console.info(`demo: ${name} はブラウザーでは使えません`);
        }
        return null;
      };
    },
  });
})();
