// 突き合わせの両側（Electron 版の CodeMirror 6 と、jade-rs）を、同じ口で動かす。
//   どちらも load（本文を入れ直す。元に戻すの履歴は空・カーソルは先頭）・select・apply（操作を 1 つ）・snap（状態を読む）を持つ。
//   snap の形: { text, sels: [[anchor, head], …]（先頭が主の選択）, topLine（画面のいちばん上に見えている行。タイトル欄が見えている間は 0）,
//   caretVisible（主の選択の head が画面に見えているか）, headLine }
import { App } from '../e2e/lib.mjs';
import { Cm } from './cm.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// 割合（0〜1）か位置を、今の本文の位置にする。書記素（絵文字の ZWJ の連なり・サロゲートの組）の途中なら、その頭へ寄せる
//   （途中の位置は、クリック・ドラッグの押す所が両側で決まらない。vocab.mjs の anchorsOf と同じ考え）
export function posOf(at, text, here) {
  if (at === 'here') return here;
  const p = Math.round(at * text.length);
  let start = 0;
  for (const { index } of new Intl.Segmenter('ja', { granularity: 'grapheme' }).segment(text)) {
    if (index > p) break;
    start = index;
  }
  return p >= text.length ? text.length : start;
}

// i の字が、CRLF の \r か
export const isCrOfCrlf = (text, i) => text[i] === '\r' && text[i + 1] === '\n';

// ---------- jade-rs ----------
export class RsSide {
  static async launch() {
    const s = new RsSide();
    // 折り返しと字の幅が CodeMirror の側（Yu Gothic UI・欄の幅いっぱい）と同じになる設定で比べる。既定の書体と本文の幅は、
    //   見た目の決めで Electron 版と違える（2026-12-22）
    s.app = await App.launch({ files: { '突.md': '' }, prefs: { docFont: 'yu-gothic-ui', pageFit: true } });
    await s.app.openMemo('突');
    await s.app.loadDoc('x\n');
    await s.app.send('frame');
    const st = await s.app.state();
    // 本文の見える所: タブの帯の下から窓の下の端まで（タイトル欄と本文は一緒にスクロールする。Electron 版の .e-scroll と同じ）
    //   本文は紙の中にあるので、紙の上と下の端で測る
    const paper = await s.app.target('#page-sb');
    s.viewTop = paper.y;
    s.viewBottom = paper.y + paper.h;
    const pane = await s.app.bounds('#pane-l');
    s.paneWidth = pane?.visible?.[2] ?? 948;
    s.contentWidth = st.editing.lines[0]?.rect?.[2] ?? 856;
    return s;
  }
  get name() {
    return 'jade-rs';
  }
  async load(text) {
    // ファイルを読むときと同じく、CRLF・単独の CR を LF にそろえて入れる（jade-core の textfile::decode。Electron 版の
    //   main/textfile.js と同じく、保存で元の改行に戻す）。load_doc は読む処理を通らないので、そろえずに入れると、
    //   ファイルからは入らない \r\n の本文になり、測り違いになった（2026-12-01 の CRLF の 28 件）
    text = text.replace(/\r\n?/g, '\n');
    this.raw = text;
    await this.app.loadDoc(text);
    await this.app.send('frame');
  }
  // jade-rs は CRLF の本文を \r\n のまま持ち、位置も \r を 1 字として数える。比べるときは \r を数えない位置
  //   （CodeMirror と同じ）にそろえ、押す・選ぶときは jade-rs の位置に戻す
  toRs(pos) {
    let i = 0;
    for (let k = 0; k < pos && i < this.raw.length; i++) if (!isCrOfCrlf(this.raw, i)) k++;
    return i;
  }
  fromRs(pos) {
    let n = 0;
    for (let i = 0; i < pos && i < this.raw.length; i++) if (!isCrOfCrlf(this.raw, i)) n++;
    // \r と \n の間に置かれたカーソルは、CodeMirror には無い位置なので、半端な値にして食い違いにする
    return isCrOfCrlf(this.raw, pos - 1) ? n + 0.5 : n;
  }
  select(a, h) {
    return this.app.select(this.toRs(a), this.toRs(h));
  }
  // 位置 pos の字の左の端（押す所）。行を描いていなければ null
  async at(pos) {
    const p = await this.app.point(this.toRs(pos));
    return p && { x: p.x + 1, y: p.y + p.h / 2 };
  }
  async apply(o, cur) {
    if (o.op === 'wait') return void (await sleep(o.ms));
    const app = this.app;
    // Ctrl+Shift+\ は、GPUI（Windows）が Shift 後の字 | で渡す（editor/mod.rs の codemirror_default_keys_in_body）。
    //   E2E の key は OS を通らないので、本物のキーボードと同じ形にして送る
    if (o.op === 'key') {
      await app.key(o.key === 'Ctrl+Shift+\\' ? 'Ctrl+|' : o.key);
      // 1 行目で戻す字下げの無い Shift+Tab は、jade-rs では題へ移る（わざと足した動き。title-shift-tab.test.mjs）。本文の操作の
      //   突き合わせなので、同じ選択のまま本文へ戻して続ける
      if (o.key === 'Shift+Tab') {
        const s = await app.state();
        if (s.focus === 'other' && !s.modal) await app.select(...s.doc.selection);
      }
    } else if (o.op === 'type') await app.type(o.text);
    else if (o.op === 'paste') {
      await app.setClipboard(o.text);
      await app.key('Ctrl+V');
    } else if (o.op === 'select') await this.select(posOf(o.from, cur.text), posOf(o.to, cur.text));
    else if (o.op === 'click') {
      const c = await this.at(posOf(o.at, cur.text, cur.sels[0][1]));
      if (!c) return 'skip';
      // ダブル・トリプルは、1 回目から順に数を上げて押す（OS と同じ並び。cm.mjs の click と同じ）
      for (let n = 1; n <= o.clicks; n++) await app.clickAt(c.x, c.y, { clicks: n, mods: o.mods ?? '' });
    } else if (o.op === 'drag') {
      const a = await this.at(posOf(o.from, cur.text));
      const b = await this.at(posOf(o.to, cur.text));
      if (!a || !b) return 'skip';
      await app.mouse('down', a.x, a.y);
      await app.mouse('move', (a.x + b.x) / 2, (a.y + b.y) / 2);
      await app.mouse('move', b.x, b.y);
      await app.mouse('up', b.x, b.y);
    }
    await app.send('frame');
    return null;
  }
  async snap() {
    const why = this.app.crashed();
    if (why) throw new Error(`jade-rs が落ちた: ${why}`);
    const s = await this.app.state();
    if (!s.doc) throw new Error('jade-rs: 本文が開いていない');
    const rawSels = s.editing.selections;
    const head = rawSels[0][1];
    this.raw = s.doc.text;
    const text = this.raw.replace(/\r\n/g, '\n');
    const sels = rawSels.map(([a, h]) => [this.fromRs(a), this.fromRs(h)]);
    const headLine = this.raw.slice(0, head).split('\n').length - 1;
    const p = await this.app.point(head);
    let caretVisible = !!p && p.y + p.h > this.viewTop + 1 && p.y < this.viewBottom - 1;
    if (!p) {
      // 画像・図の行は、字を並べないので point が null になる。行の枠が見えていれば、カーソルも見えている
      const b = await this.app.bounds(`#ln-${headLine}`);
      caretVisible = !!b?.visible && b.visible[3] > 1 && b.visible[1] < this.viewBottom - 1 && b.visible[1] + b.visible[3] > this.viewTop + 1;
    }
    // dirty: 未保存の印（load は保存済みとして入れる）
    return { text, sels, topLine: s.editing.scroll[0], caretVisible, headLine, focus: s.focus, dirty: !!s.doc.dirty };
  }
  close() {
    return this.app.close();
  }
}

// ---------- Electron 版（CodeMirror 6） ----------
// 印の付かないふつうの行（.cm-line だけ。カーソルの行の cm-activeLine は付いてもよい）を探す式。引用・コールアウト・
//   見出しなどの行は、余白や左の線がふつうの行と違う
const PLAIN_LINE = `[...document.querySelectorAll('.cm-line')].find((l) => [...l.classList].every((c) => c === 'cm-line' || c === 'cm-activeLine'))`;
export class CmSide {
  static async launch({ width, height, contentWidth }) {
    const s = new CmSide();
    s.w = width;
    s.h = height;
    s.contentWidth = contentWidth;
    s.cm = await Cm.launch({ width: width + 40, height: height + 40 });
    return s;
  }
  get name() {
    return 'CodeMirror';
  }
  async load(text) {
    // Electron 版の未保存の印は、本文が保存した時の本文と違うか（renderer/editor.js 64 行 isKeyDirty）
    this.saved = text.replace(/\r\n?/g, '\n');
    await this.cm.load(text, this.w, this.h);
    // jade-rs の本文のスクロールバーは、乗せている間だけ字の上に重ねて描き、本文の幅を取らない（scrollbar.rs の page）。
    //   Electron 版はバーの幅を本文から取るので、長い本文で字の箱が 9px ほど狭くなり、下の確かめで毎回落ちていた
    //   （2026-12-22。many の本文の 1 件ごとに両側を立ち上げ直し、短い表が 15 分で終わらなかった）。バーの幅だけ欄を広げる
    await this.cm.eval(
      `(() => { const sc = document.querySelector('.e-scroll'); sc.parentElement.style.width = (${this.w} + sc.offsetWidth - sc.clientWidth) + 'px'; })()`,
    );
    // 本文の欄の幅を jade-rs と同じにする（.e-page の幅の上限。style.css 446 行の padding の分を足す）。
    //   jade-rs の行の枠（contentWidth）は余白を除いた字の箱なので、ふつうの行の左右の余白（左 6px・右 2px。
    //   style.css 531 行の説明）も足す。引用・コールアウトの行は余白が違うので読まない（2026-12-12 のレビュー）
    const pad = Math.min(40, Math.max(16, this.w * 0.04));
    const linePad = await this.cm.eval(
      `(() => { const l = ${PLAIN_LINE}; if (!l) return null; const s = getComputedStyle(l); return parseFloat(s.paddingLeft) + parseFloat(s.paddingRight); })()`,
    );
    if (linePad === null) throw new Error('CodeMirror の本文に、印の付かないふつうの行が無く、行の余白を読めない（sides.mjs の CmSide.load）');
    await this.cm.eval(`document.querySelector('.e-page').style.maxWidth = '${this.contentWidth + linePad + 2 * pad}px'`);
    await this.cm.frame();
    // 両側の字の箱の幅がそろっているかを確かめる。そろっていないと、折り返す位置が両側で変わり、折り返した行の
    //   ↑↓・Home・End が本物の差でないのに食い違う（2026-12-12。窓の幅が変わって 10 件出た）。
    //   引用・コールアウトの行は余白と左の線が違うので、印の付かないふつうの行で測る（2026-12-12 のレビュー）
    const inner = await this.cm.eval(
      `(() => { const l = ${PLAIN_LINE}; if (!l) return null; const s = getComputedStyle(l); return l.getBoundingClientRect().width - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight); })()`,
    );
    if (inner === null) throw new Error('CodeMirror の本文に、印の付かないふつうの行が無く、字の箱の幅を確かめられない（sides.mjs の CmSide.load）');
    if (Math.abs(inner - this.contentWidth) > 0.5) {
      throw new Error(`CodeMirror の字の箱の幅 ${inner}px が、jade-rs の ${this.contentWidth}px と違う（sides.mjs の CmSide.load）`);
    }
  }
  select(a, h) {
    return this.cm.select(a, h);
  }
  async at(pos) {
    const c = await this.cm.coords(pos);
    if (!c) return null;
    const st = await this.cm.state();
    const top = 0;
    // 見えない所（スクロールの外）は押さない
    if (c.bottom < top || c.top > top + st.viewport[1]) return null;
    return { x: c.x + 1, y: c.y };
  }
  async apply(o, cur) {
    if (o.op === 'wait') return void (await sleep(o.ms));
    const cm = this.cm;
    if (o.op === 'key') await cm.key(o.key);
    else if (o.op === 'type') await cm.type(o.text);
    else if (o.op === 'paste') await cm.paste(o.text);
    else if (o.op === 'select') await cm.select(posOf(o.from, cur.text), posOf(o.to, cur.text));
    else if (o.op === 'click') {
      const c = await this.at(posOf(o.at, cur.text, cur.sels[0][1]));
      if (!c) return 'skip';
      await cm.click(c.x, c.y, { clicks: o.clicks, mods: o.mods ?? '' });
    } else if (o.op === 'drag') {
      const a = await this.at(posOf(o.from, cur.text));
      const b = await this.at(posOf(o.to, cur.text));
      if (!a || !b) return 'skip';
      await cm.mouse('mousePressed', a.x, a.y);
      await cm.mouse('mouseMoved', (a.x + b.x) / 2, (a.y + b.y) / 2, { buttons: 1 });
      await cm.mouse('mouseMoved', b.x, b.y, { buttons: 1 });
      await cm.mouse('mouseReleased', b.x, b.y);
      await cm.frame();
    }
    return null;
  }
  async snap() {
    const s = await this.cm.state();
    if (s.errors.length) throw new Error(`CodeMirror の側で例外: ${s.errors.join(' / ')}`);
    return { text: s.text, sels: s.selections.length > 1 ? [s.selections[s.mainIndex], ...s.selections.filter((_, i) => i !== s.mainIndex)] : s.selections, topLine: s.scroll.topLine, caretVisible: !!s.caret?.visible, headLine: s.headLine, focus: s.focused ? 'editor' : 'other', dirty: s.text !== this.saved };
  }
  close() {
    return this.cm.close();
  }
}

export async function launchBoth() {
  const rs = await RsSide.launch();
  const cm = await CmSide.launch({ width: rs.paneWidth, height: rs.viewBottom - rs.viewTop, contentWidth: rs.contentWidth });
  return { rs, cm, sleep };
}
