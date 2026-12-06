// Electron 版の編集欄（CodeMirror 6）を、アプリと同じ拡張・キーの割り当てで立てる（画面側）。
//   Electron 版の test/renderer/randomops.js の mount と同じく、mdeditor.js の initCodeEditor・createDocState を使う。
//   貼り付けの受け口は、アプリ（editor.js 390 行）と同じく、URL のリンク化（format.js）と表（tableedit.js）を先に通す。
//   画像の貼り付け・ファイルのドロップ・保存は、ファイルや画面の外に出るので何もしない。
//   Electron 版のリポジトリは読むだけ（?jade= の file URL から import する）。
const params = new URLSearchParams(location.search);
const JADE = params.get('jade'); // 例: file:///C:/projects/Jade
// 長い行を折り返さない CodeMirror 6（jade-rs の設定「長い行を枠の中で折り返す」をオフにしたときの手本）。Electron 版は mdeditor.js 144 行で
//   EditorView.lineWrapping をいつも入れているので、ソースは変えずに、折り返しの CSS を打ち消す。CodeMirror 6 は .cm-content の
//   white-space を測って折り返すかを決める（@codemirror/view の HeightOracle）ので、view.lineWrapping も false になるはず
//   （state の wrap で確かめる）
const NOWRAP = params.get('nowrap') === '1';

for (const css of ['themes.css', 'style.css']) {
  const link = document.createElement('link');
  link.rel = 'stylesheet';
  link.href = `${JADE}/renderer/${css}`;
  document.head.append(link);
}
if (NOWRAP) {
  const style = document.createElement('style');
  style.textContent = '.cm-content.cm-lineWrapping { white-space: pre !important; word-break: normal !important; overflow-wrap: normal !important; flex-shrink: 0 !important; }';
  document.head.append(style);
}

const cmMod = await import(`${JADE}/renderer/vendor/codemirror.js`);
const md = await import(`${JADE}/renderer/mdeditor.js`);
const { pasteLink } = await import(`${JADE}/renderer/format.js`);
const { pasteTable } = await import(`${JADE}/renderer/tableedit.js`);
const { EditorView, EditorSelection } = cmMod;

const errors = [];
window.addEventListener('error', (e) => errors.push(`例外: ${e.message}`));
const origError = console.error;
console.error = (...a) => {
  errors.push(`console.error: ${a.map((x) => (x instanceof Error ? x.message : String(x))).join(' ')}`);
  origError.apply(console, a);
};

md.initCodeEditor({
  onChange() {},
  onPaste: (e, v) => pasteLink(e, v) || pasteTable(e, v),
  onDropFiles() {},
  imageFolder: () => '',
  titleOf: () => '',
  onLockedInput() {},
});

const scroller = document.getElementById('scroller');
const host = document.getElementById('host');
let view = null;

// 次の描画まで待つ（CodeMirror の測り直しは requestAnimationFrame で走る）
const frame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));

// 1 本の選択を [anchor, head] で
const pair = (r) => [r.anchor, r.head];

window.cm = {
  // 本文を入れ直す（履歴は空。カーソルは先頭。jade-rs の load_doc と同じ）。w・h は .e-scroll の大きさ（px）
  async load(doc, w, h) {
    document.documentElement.style.overflow = 'hidden';
    const edit = scroller.parentElement;
    edit.style.width = `${w}px`;
    edit.style.height = `${h}px`;
    // .e-scroll の高さも決めて置く（窓より低くしたときに、flex の伸びで窓の高さまで広がったため）
    scroller.style.height = `${h}px`;
    scroller.style.flex = 'none';
    // 編集欄は 1 つを使い回し、中身だけを入れ替える（setState で元に戻すの履歴も空になる。タブを開き直したのと同じ）
    if (!view) {
      view = md.createEditor(host, scroller);
      md.setActiveEditor(view);
    }
    view.setState(md.createDocState(doc));
    scroller.scrollTop = 0;
    view.focus();
    errors.length = 0;
    await frame();
    return this.state();
  },
  // 選択を置く（jade-rs の select と同じ。本文にフォーカスし、カーソルが見える所まで流す）
  // 閲覧専用にする・戻す（Electron 版の鍵ボタンと同じ。mdeditor.js の setViewLocked）
  async lock(on) {
    md.setViewLocked(view, on);
    await frame();
  },
  async select(anchor, head = anchor) {
    view.dispatch({ selection: EditorSelection.single(anchor, head), scrollIntoView: true });
    view.focus();
    await frame();
  },
  // 貼り付け（OS のクリップボードを使わず、貼り付けの出来事を編集欄に送る。CodeMirror は clipboardData から読む）
  async paste(text, html = null) {
    const dt = new DataTransfer();
    dt.setData('text/plain', text);
    if (html) dt.setData('text/html', html);
    view.contentDOM.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
    await frame();
  },
  frame,
  // 打鍵の遅れを測る用意（feel.mjs）: keydown を受けた時刻から、その打鍵で本文が変わり、CodeMirror が次のコマで測り終えるまで。
  //   ブラウザが描く（paint）時間は入らない。次のコマを待つ時間（offscreen 120fps で 8.3ms まで）は入る
  armLatency() {
    if (!this.lat) {
      this.lat = { samples: [], t0: 0 };
      view.contentDOM.addEventListener('keydown', () => (this.lat.t0 = performance.now()), true);
      this.latListener = (u) => {
        if (!u.docChanged || !this.lat.t0) return;
        const t0 = this.lat.t0;
        this.lat.t0 = 0;
        u.view.requestMeasure({ read() {}, write: () => this.lat.samples.push(performance.now() - t0) });
      };
    }
    // 本文を入れ直す（load の setState）と足した設定が消えるので、入っていなければ足し直す
    if (!view.state.facet(EditorView.updateListener).includes(this.latListener)) {
      view.dispatch({ effects: cmMod.StateEffect.appendConfig.of(EditorView.updateListener.of(this.latListener)) });
    }
    this.lat.samples = [];
  },
  latency() {
    return this.lat?.samples ?? [];
  },
  // 編集欄に入っているキーの割り当ての全部（keymap の facet。defaultKeymap・historyKeymap と、Jade が足したもの）。
  //   語彙の漏れを機械で見るために使う（vocab.mjs の KEYS と突き合わせる）。Windows で効く名前（win があればそれ）
  bindings() {
    return view.state.facet(cmMod.keymap).flat().flatMap((b) => {
      const key = b.win ?? b.key;
      if (!key) return [];
      const out = [{ key, run: b.run?.name || '(無名)', scope: b.scope ?? 'editor' }];
      if (b.shift) out.push({ key: `Shift-${key}`, run: b.shift.name || '(無名)', scope: b.scope ?? 'editor' });
      return out;
    });
  },
  // 本文の位置 pos の字の、窓の中の座標（クリックの位置を決めるため。行を描いていなければ null）
  coords(pos, side = 1) {
    const c = view.coordsAtPos(pos, side);
    return c && { x: c.left, y: (c.top + c.bottom) / 2, top: c.top, bottom: c.bottom };
  },
  // 本文の行の数と、画面に見える本文の領域
  state() {
    const s = view.state;
    const main = s.selection.main;
    const box = scroller.getBoundingClientRect();
    // 画面のいちばん上に見えている本文の行（タイトル欄が見えている間は 0）
    const topY = Math.max(0, box.top - view.documentTop);
    const topBlock = view.lineBlockAtHeight(topY);
    const topLine = s.doc.lineAt(topBlock.from).number - 1;
    const headLine = s.doc.lineAt(main.head).number - 1;
    const c = view.coordsAtPos(main.head, main.assoc || 1) ?? view.coordsAtPos(main.head, -1);
    const caret = c ? { y: c.top - box.top, h: c.bottom - c.top, visible: c.bottom > box.top && c.top < box.bottom } : null;
    return {
      text: s.doc.toString(),
      selection: pair(main),
      selections: s.selection.ranges.map(pair),
      mainIndex: s.selection.mainIndex,
      scroll: { px: scroller.scrollTop, topLine, max: scroller.scrollHeight - scroller.clientHeight },
      headLine,
      caret,
      viewport: [box.width, box.height],
      // 折り返しているか（CodeMirror 6 の view.lineWrapping）と、横のスクロールの位置・ずらせる一番大きな量・カーソルの左端（本文の欄の左から。px）
      wrap: view.lineWrapping,
      hscroll: { px: scroller.scrollLeft, max: scroller.scrollWidth - scroller.clientWidth, caretX: c ? c.left - box.left : null },
      focused: view.hasFocus,
      errors: [...errors],
    };
  },
};
window.cmReady = true;
