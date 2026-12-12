// アプリ全体の無作為の操作（Electron 版の test/soak/run.js の書き起こしに、親の指示の操作と約束を足したもの。docs/parity-random.md）。
//   ウィンドウを出さない release 版を、種から決まる並びで操作し続け、約束（不変条件）が破れないかを見張る。
//
//   いちばん大事な約束は「書いた内容が失われない」。編集欄に出ている本文を正として控え（model）、次を確かめる:
//     ・保存したら、ファイルがその本文と同じ（frontmatter があれば、その後ろが本文）
//     ・再起動したら、保存していない本文（下書き）も、保存した本文も、そのまま戻る
//     ・ほかのアプリがファイルを書き換えたら（編集していないメモ）、開いたときにその中身が出る
//     ・未保存のタブを閉じて「破棄」したら保存した本文に、「キャンセル」なら本文のまま
//   ほかに、毎回の操作のあとで:
//     ・落ちない（panic）。errors.log に何も書かれない。エラーのお知らせ（できません・失敗 など）が出ない
//     ・何も押していないときに、運んでいる途中（GPUI の運び・タブが薄いまま・落とす先の層）・開いたままの箱
//       （確認の画面・パレット・設定）が残っていない。ウィンドウの中のどこかにフォーカスがある
//     ・状態と描いた物が食い違わない: 選んでいるタブが 1 つ。タブの字が見える濃さで、地と同じ色でなく、タブの外にはみ出していない
//     ・タブの帯の約束（tools/e2e/tabstrip.mjs。両方のペインで、タブが重ならない・題と閉じるボタンが自分のタブの中・数が合う）
//     ・フォーカスは、いつも見えている物にある（検索の欄にあるなら、検索の欄が見えている）
//   ときどき（と再起動の後）: Ctrl+P・Ctrl+Shift+P・Ctrl+, が開く（確認の画面が出ているときを除く）。
//   再起動の前後で、見えている物（サイドバー・情報パネル・分割・タブ・選択中のタブ）が同じ
//   決まった回数ごとに、プロセスのメモリ（Private Bytes）が増え続けていないかも見る。
//
//   回し方は tools/e2e/random/run.mjs（長く）と cases/random-app.test.mjs（短く。関門 ②）。
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { App, EXTERNAL_TIMEOUT, REPO, processMemory, waitUntil } from '../lib.mjs';
import { encodeRgbaPng } from '../../bench-image-lib.mjs';
import { rng } from './rng.mjs';
import { hoverLink } from './hover.mjs';
import { tabStripProblems } from '../tabstrip.mjs';
import { DROPPED_THEMES } from '../../theme-css.mjs';
import { findProblems, searchListProblems } from '../searchlist.mjs';

// 最初のメモ（Electron 版の soak と同じ。記法をひととおり含む）と、フォルダの中のメモ
const MEMOS = {
  // 終わりの行の、自分を指すリンク（目次の形。箇条書き・引用の終わりの行も）は jade-rs で足した。リンクのプレビューの中身を
  //   求めるとき、リンク先の編集欄を読み、自分を指すと update の中の自分を読んで落ちた（2.6.0。cases/linkpreview。
  //   乗せる手は Soak.maybeHover）
  見出しと装飾: '# 見出し\n\n本文 **太字** と *斜体* と `code` と [[箇条書き]] と #タグ\n\n目次: [[見出しと装飾]] と [[見出しと装飾#見出し]]\n',
  箇条書き: '- 項目\n  - 入れ子\n- [ ] 未完了\n- [x] 完了\n\n1. 番号\n2. 次\n\n上へ: [[箇条書き]]\n',
  表: '| 列A | 列B |\n|---|---|\n| 1 | **太** |\n| `c` | [[見出しと装飾]] |\n',
  コードと数式: '```js\nconst a = 1;\n```\n\n$$\nx^2\n$$\n\n本文 $y$ です\n',
  引用: '> 引用\n> 2 行目\n\n> [!NOTE] 補足\n> 本文\n\npassword: hunter2\n\n自分へ: [[引用]]\n',
  '箱/中の紙': '# 中の紙\n\n箱の中のメモ\n',
  // 同じ名前のメモ（大文字と小文字だけが違う。タブの見分けは大文字・小文字を区別しないので、フォルダ名が付く。nav.js の tabHints）。
  //   見分けの付いたタブの幅が中身より小さく計られた（R121）。控えは題で引くので、題の字は変えておく
  '箱/Memo': '# Memo\n\n箱の大きい Memo\n',
  '棚/memo': '# memo\n\n棚の小さい memo\n',
  // 長いメモ（本文の中の検索で、描いた範囲より遠い当たりへ移る。R135）。目印は 20 行目と 280 行目だけ
  長い控え: `${['# 長い控え', ...Array.from({ length: 300 }, (_, k) => (k + 1 === 20 || k + 1 === 280 ? `${k + 1} 行目の目印` : `${k + 1} 行目の文`))].join('\n')}\n`,
};
// 起動したときに開いておくタブ（見分けの付くタブを、最初から帯に出す）
const START_TABS = ['vault/箱/Memo.md', 'vault/棚/memo.md'];
const TEXTS = ['あ', 'abc', '**', '`', '[[', '#', '- ', '| x |', '$', '> ', '日本語の文', ' ', '1. ', '（'];
const KEYS = ['Enter', 'Backspace', 'Delete', 'Tab', 'Shift+Tab', 'Ctrl+B', 'Ctrl+I', 'Ctrl+Z', 'Ctrl+Y', 'Escape', 'ArrowDown', 'ArrowUp', 'End', 'Home', 'PageDown', 'PageUp'];
const THEMES = ['light', 'dark', 'solarized-osaka', 'solarized-okinawa', 'ledger'];
const STATUSES = ['進行中', '完了', '保留', '中止'];
// ステータスの名前と、frontmatter に書く値（jade_core::status の key）
const STATUS_KEYS = { 進行中: 'active', 完了: 'done', 保留: 'on-hold', 中止: 'dropped' };
// 伏せる値（見本のメモ「引用」）。描いた字に、その一部（3 字以上の続き）が出たら漏れとみなす
const SECRET = 'hunter2';
const SECRET_PART = /hun|unt|nte|ter2/;
// エラーのお知らせとみなす文（Electron 版の soak の「画面側でエラー」にあたる）
const ERROR_NOTICE = /できません|できませんでした|失敗|エラー|食い違|読めません|見つかりません/;
// OS のごみ箱へ移す時間の見せかけ（e2e_outside.rs の trash）。画面のスレッドで移すと、削除のたびにこれより長く止まる
const SLOW_TRASH_MS = 300;
// どの操作でも、画面のスレッドが 1 回でこれより長く止まったら破れ（R116。e2e/mod.rs の stall）。人が引っかかりを感じない
//   100ms（cases/delete-stall.test.mjs）は、ここでは使わない: 1 回ずつ測るので、関門 ② で同時に回るほかの E2E が CPU を
//   使う分の揺れを、3 回の一番短いもので消せない（2026-12-01 の実測: 4 つの種・120 回ずつで、移動を除く全部の操作が 52ms
//   以下。メモ 3,000 件のアプリを 8 つ同時に回したときは、1 回だけ 227ms）。見せかけのごみ箱（300ms）を画面のスレッドで待つ
//   不具合は必ず落とし、揺れでは落ちないよう、その間に置く
// 調べるとき（JADE_SOAK_STALL_MS）だけ上げられる: 止まりより後ろで起きる別の破れ（保存が書かれないなど）を、止まりで先に
//   止まらずに当てに行くため。関門では使わない
const STALL_LIMIT_MS = Number(process.env.JADE_SOAK_STALL_MS) || 250;
// 操作の後に、リンクに乗せる手を挟む割合（maybeHover）
const HOVER_RATE = 0.25;
// 止まりの既知（操作の種類 → 説明）。右クリックの「ファイルを移動」（R117）と名前の変更（R122）は、履歴の移し替えを画面の
//   スレッドの外へ出して直したので外した（2026-12-01）。履歴の移し替えの遅さも見せかけて起動する（SLOW_HISTORY_MS）
const KNOWN_STALL = {
  // 名前の変更でリンクを書き換えるときは、ほかのメモのファイルを画面のスレッドで書く（app/rename.rs の rewrite_memos）。遅いディスクでは
  //   止まる。保存を裏へ出した枝（R162 の 3）の後に、別の枝で直す（2026-12-02）。リンクを書き換えない名前の変更は、今までどおり見る
  renameLinks: 'R162（リンクの書き換え）',
};
// 履歴（版）の移し替えの時間の見せかけ（history_move.rs）。画面のスレッドで移すと、移動・名前の変更のたびにこれより長く止まる
const SLOW_HISTORY_MS = 300;

// 操作の重み（Electron 版の soak の 8 種に、親の指示の操作を足した）
const OPS = [
  [30, 'type'], [20, 'key'], [10, 'open'], [8, 'cursor'], [10, 'save'], [2, 'restart'], [4, 'external'], [3, 'prefs'],
  [3, 'tab'], [3, 'close'], [4, 'drag'], [2, 'split'], [2, 'search'], [2, 'palette'], [2, 'status'], [1, 'settings'],
  [1, 'new'], [1, 'delete'], [1, 'lock'], [1, 'panels'], [1, 'zoom'], [3, 'probe'],
  [4, 'prefs'], [2, 'userPrefs'], [2, 'rename'], [1, 'move'],
  // フォルダの名前の変更・削除を、保存（書いている途中）と重ねる（保存を裏へ出した後のレビュー。R162 の 3）
  [1, 'folderRename'], [1, 'folderDelete'],
  // 一覧の右クリックのメニューから（R116。前はメニューからは「ファイルを移動」だけで、削除はパレットからだけだった）
  [2, 'ctxDelete'], [2, 'ctxOpen'],
  // 分割の仕切りを動かす・窓の幅を変える（タブの帯の幅が変わる。R121）
  [2, 'divider'], [2, 'resize'],
  // 本文の中の検索（Ctrl+F。打つ・次へ・前へ。R135）
  [3, 'find'],
  // タブを、描き直しを待たずに続けて押す（ダブルクリックと同じ。操作中でないペインのタブだと、前のペインの切り替えは「入れ替え」で、
  //   2 回目の押しも古い画面に届いて行って戻り、同じ無題が両方のペインに入った。2026-12-02 のユーザーの試し）
  //   OPS に足したので、同じ種でも、8324d777 より前・main とは操作の並びが違う（前の種の番号の結果とは比べられない）
  [2, 'rapidTab'],
];
// 本文の位置を覚えるポップアップ（補完・表のメニュー）を出したまま、本文やカーソルを変える並びの操作の重み（cases/random-popups）。
//   OPS に混ぜると、関門の種（random-app）の並びが変わり、前からある別の止まり（混んだ PC で 250ms を超える操作）に当たって
//   関門が揺れるので、別の表にする（2026-12-02）
export const POPUP_OPS = [
  // 補完（[[・#・/）を出したまま、補完を通らずにカーソル・本文を変えてから、選ぶキーを押す（2.5.0 からの「[[」→ Ctrl+Z → Enter で
  //   落ちた不具合。1 回の操作にまとめないと、打つ・元に戻す・Enter が続く並びは、ほとんど出ない）
  [6, 'complete'],
  // 表のセルの右クリックのメニューを出したまま、本文を変えてから（元に戻す・やり直す・打つ）、出ていた所の項目を押す
  //   （2.5.0 からの、メニューが覚えた古い位置で表を書き換えて落ちた不具合）
  [6, 'tableMenu'],
  // 表のセルで打って、いろいろな終わり方（別のセル・表の外・Enter・Tab・閲覧専用の切り替え・Esc）でやめる。約束: Esc を押さない限り、
  //   セルに打った字は本文に入る（前は、別のセルを押す・閲覧専用に切り替えると消えた。cases/cell-commit）
  [4, 'cellEdit'],
  // 補完・表のメニューを出したまま、確認の画面を出し（未保存のタブを Ctrl+W で閉じる）、「キャンセル」を押す。約束: 確認が閉じ、
  //   タブは残る（前は、補完の窓が確認の上に残ってボタンを覆い、押した点を受け取って、確認が閉じなかった。R191）
  [3, 'askOver'],
  // 間に挟む、軽い操作（メモを替える・打つ・キー・カーソル・タブ）
  [3, 'open'], [4, 'type'], [3, 'key'], [2, 'cursor'], [1, 'tab'],
];
// テーマごとの標準の配色（朝桜・若竹・翠夜・宵月。themes_gen.rs の preset-*）を、設定の mdColors の形 { theme: { 名前: '#rrggbb' } } にする。
//   若竹（Jade 向け）・翠夜（Deep Jade 向け）は、jade-rs で出さないテーマの配色なので、読み替える先（Light・Dark）に当てる（R170）
function presetSchemes() {
  const src = readFileSync(join(REPO, 'apps', 'jade-gpui', 'src', 'themes_gen.rs'), 'utf8');
  const out = [];
  //   日本語の名前は、訳の印 crate::i18n::n_(…) で包んである（docs/i18n.md）
  for (const m of src.matchAll(/id: "(preset-[\w-]+)",\s*name: (?:crate::i18n::n_\()?"([^"]+)"\)?,\s*theme: "([\w-]+)",\s*colors: &\[([\s\S]*?)\]/g)) {
    const colors = Object.fromEntries([...m[4].matchAll(/\("(\w+)", 0x([0-9a-f]{6})[0-9a-f]{2}\)/g)].map((c) => [c[1], `#${c[2]}`]));
    out.push({ id: m[1], name: m[2], theme: DROPPED_THEMES[m[3]] ?? m[3], colors });
  }
  return out;
}
export const PRESETS = presetSchemes();

// 設定の 1 項目の切り替え（[名前, 値の候補]）。ユーザーの設定の組（ブロックの形・すりガラス・記号を常に見せる・書式ツールバー・
// 行番号・字体 Noto Sans JP と 0xProto・標準の配色）を含める。設定の組み合わせで起きる不具合が多いため
const PREF_CHOICES = [
  ['theme', THEMES],
  ['shape', ['frame', 'block']],
  ['windowGlass', [true, false]],
  ['alwaysShowMarks', [true, false]],
  ['lineNumbers', [true, false]],
  ['formatBar', [true, false]],
  ['statusBar', [true, false]],
  ['activeLine', [true, false]],
  ['uiSize', [13, 15, 17]],
  ['docFont', ['noto-sans', 'meiryo', 'mono']],
  ['docFontLatin', ['0xproto', 'consolas']],
  ['uiFont', ['noto-sans', 'meiryo']],
  ['uiFontLatin', ['0xproto', 'consolas']],
];

// どの状態でも開くはずのキー（確認の画面が出ているときを除く）と、開いたことの見分け方
const ALWAYS_OPEN = [
  ['Ctrl+P', (s) => s.quick !== null],
  ['Ctrl+Shift+P', (s) => s.quick !== null],
  ['Ctrl+,', (s) => !!s.settings],
];

class Broken extends Error {}
const fail = (m) => {
  throw new Broken(m);
};

// 控え: メモ（題）ごとの、ファイルの相対パス・frontmatter（元の文字。無ければ null）・ファイルの本文・編集中の本文
function initialModel() {
  return Object.fromEntries(
    Object.entries(MEMOS).map(([key, body]) => {
      const title = key.split('/').pop();
      return [title, { rel: `${key}.md`, file: `vault/${key}.md`, fm: null, disk: body, text: body }];
    }),
  );
}
const fileOf = (m) => (m.fm === null ? m.disk : `---\n${m.fm}\n---\n${m.disk}`);
const center = (b) => [b.x + b.w / 2, b.y + b.h / 2];

// 色 #rrggbbaa の、相対輝度（WCAG）と、2 つの色の明るさの比
function luminance(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
const contrast = (a, b) => {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
};

export class Soak {
  constructor(app, seed, ops = OPS) {
    this.app = app;
    this.seed = seed;
    this.opTable = ops; // 操作の重みの表（OPS か POPUP_OPS）
    this.r = rng(seed);
    // 乗せる手を挟むかを決める、別の種（maybeHover）
    this.side = rng(BigInt(seed) ^ 0x5eedn);
    this.model = initialModel();
    this.ops = []; // 行った操作（失敗したときに出す）
    this.counts = {};
    this.newCount = 0;
    this.errorsSeen = 0;
    this.heap = [];
    this.known = {}; // 当たった既知の不具合と回数
    this.prefs = { alwaysShowMarks: false }; // 変えた設定（約束の見方が変わる項目）
    this.renameCount = 0;
    this.createdAt = {}; // この起動で作ったメモ（ファイル → 作った時刻）
    this.kind = null; // 今の操作の種類（止まりを種類ごとに覚える）
    this.stalls = {}; // 操作の種類ごとの、画面のスレッドの止まりの最大（ミリ秒）
  }

  log(kind, text) {
    this.kind = kind;
    this.ops.push(text);
    this.counts[kind] = (this.counts[kind] ?? 0) + 1;
  }
  titleOf(file) {
    return Object.keys(this.model).find((t) => this.model[t].file === file) ?? null;
  }

  // 開いているメモの本文を控えに写す（編集の操作のあと。編集欄に出ているものを正とする）
  async sync() {
    const s = await this.app.state();
    const t = s.doc && this.titleOf(s.doc.file);
    if (t) this.model[t].text = s.doc.text;
    return s;
  }

  // 既知の不具合に当たった（落とさずに数え、終わりに出す。直す担当は親が決める）
  hitKnown(id) {
    this.known[id] = (this.known[id] ?? 0) + 1;
    this.ops[this.ops.length - 1] += `（既知の不具合 ${id} に当たった）`;
  }

  // Ctrl+P で開く（開いたら、控えの本文と同じものが出ていること）
  async open(title, { want = this.model[title].text, timeout = 5000 } = {}) {
    const m = this.model[title];
    // 保存した直後の新しいメモは、一覧に載るまで Ctrl+P の候補にも出ない（既知。waitListed）
    await this.waitListed(m.file);
    // フォルダの名前も打つ（同じ名前のメモの、どちらかに決めるため。Ctrl+P はフォルダのパスも含めて探す。quick_open.rs の rank）。
    //   ルートに移った方は、フォルダの名前で決められず、もう一方も候補に並ぶので、違う方が開いたら次の候補を選び直す
    const query = m.rel.replace(/\.md$/, '').split('/').join(' ');
    const twins = Object.keys(this.model).filter((t) => t.toLowerCase() === title.toLowerCase()).length;
    for (let k = 0; k < twins; k++) {
      await this.app.key('Ctrl+P');
      await this.app.waitFor((s) => s.focus === 'quick', { message: 'Ctrl+P の欄が開く' });
      await this.app.type(query);
      await this.app.waitFor((s) => s.quick === query, { message: `Ctrl+P の欄に「${query}」が入る` });
      for (let i = 0; i < k; i++) await this.app.key('ArrowDown');
      await this.app.key('Enter');
      const ok = await this.app.waitFor((s) => s.doc?.file === m.file && s.quick === null, { timeout: k + 1 < twins ? 1500 : timeout, message: `「${m.file}」が開く` }).then(
        () => true,
        (e) => {
          if (k + 1 >= twins) throw e;
          return false;
        },
      );
      if (ok) break;
    }
    return this.app.waitFor((s) => s.doc?.file === m.file && s.doc.text === want, { timeout, message: `「${title}」を開くと、控えの本文と違う\n  控え: ${JSON.stringify(want)}` }).catch(async (e) => {
      const shown = (await this.app.state()).doc?.text;
      fail(`${e.message}\n  出た: ${JSON.stringify(shown)}`);
    });
  }

  // 操作の後に、ときどき（HOVER_RATE）、開いているメモの本文のリンクの 1 つに、マウスを乗せる（半分は Ctrl を押して。
  //   そうでなければ、出るまでの 0.5 秒より長く待つ）。小窓を出した後は、1 行目の上へマウスを離す（後の操作の押す所を覆わない）。
  //   約束は、落ちないこと（check が見る）。確認の画面・パレットが出ているとき・本文が無いときは何もしない
  async maybeHover() {
    const { app, side } = this;
    if (side.float() >= HOVER_RATE) return;
    const at = side.float();
    const ctrl = side.float() < 0.5;
    const s = await app.state();
    if (!s.doc || s.ask || s.quick !== null || s.modal || s.settings) return;
    await hoverLink(app, s.doc.text, { at, ctrl, onPick: (l) => this.log('hover', `リンク ${l.text} に${ctrl ? ' Ctrl を押して' : ''}乗せる`) });
  }

  // 本文にフォーカスを戻す（ほかの所にフォーカスがあるときに、入力・キーの前で。選択はそのまま）
  async focusEditor(s) {
    if (s.focus === 'editor' || !s.doc) return;
    const [a, h] = s.doc.selection;
    await this.app.select(a, h);
  }

  async step() {
    const { app, r, model } = this;
    let s = await app.state();
    const titles = Object.keys(model);
    let kind = r.weighted(this.opTable);
    const active = s.doc && this.titleOf(s.doc.file);
    if (!active && ['type', 'key', 'complete', 'tableMenu', 'cellEdit', 'askOver', 'cursor', 'save', 'status', 'lock', 'delete', 'rename', 'move'].includes(kind)) kind = 'open';

    if (kind === 'open') {
      const t = r.pick(titles);
      this.log(kind, `開く「${t}」`);
      return this.open(t);
    }
    if (kind === 'type' || kind === 'key') {
      await this.focusEditor(s);
      if (kind === 'type') {
        const text = r.pick(TEXTS);
        this.log(kind, `入力 ${JSON.stringify(text)}`);
        await app.type(text);
      } else {
        const key = r.pick(KEYS);
        this.log(kind, `キー ${key}`);
        await app.key(key);
      }
      return this.sync();
    }
    if (kind === 'complete') {
      await this.focusEditor(s);
      const trigger = r.pick(['[[', '#', '/']);
      const between = r.pick(['Ctrl+Z', 'Ctrl+Y', 'select', 'click', 'Ctrl+Tab', 'none']);
      const end = r.pick(['Enter', 'Tab', 'ArrowDown', 'Escape']);
      const ratio = r.float();
      this.log(kind, `補完 ${JSON.stringify(trigger)} → ${between} → ${end}`);
      await app.type(trigger);
      // タブを切り替える前に、打ったメモの控えをそろえる
      await this.sync();
      if (between === 'select' || between === 'click') {
        const t = (await app.state()).doc?.text ?? '';
        const at = Math.round(ratio * t.length);
        if (between === 'select') await app.select(at);
        else {
          const p = await app.point(at);
          if (p) await app.clickAt(p.x + 1, p.y + p.h / 2);
        }
      } else if (between !== 'none') await app.key(between);
      await this.sync();
      await app.key(end);
      return this.sync();
    }
    if (kind === 'askOver') {
      await this.focusEditor(s);
      const pop = r.pick(['complete', 'tableMenu']);
      const cellAt = r.float();
      if (pop === 'tableMenu') {
        if (this.model['表'] && (!s.doc || this.titleOf(s.doc.file) !== '表')) {
          this.log('open', '開く「表」（確認の画面のため）');
          await this.open('表');
        }
      }
      this.log(kind, `${pop === 'complete' ? '補完' : '表のメニュー'}を出したまま Ctrl+W → キャンセル`);
      const t = (await app.state()).doc?.text ?? '';
      // 未保存にして（確認が出るように）、本文の尻で打つ
      await app.select(t.length);
      await this.focusEditor(await app.state());
      await app.type(pop === 'complete' ? '[[' : 'x');
      await this.sync();
      if (pop === 'tableMenu') {
        await app.send('frame');
        const cells = Object.values((await app.state()).editing?.cells ?? {});
        if (cells.length) {
          const c = cells[Math.min(cells.length - 1, Math.floor(cellAt * cells.length))];
          await app.clickAt(c[0] + c[2] / 2, c[1] + c[3] / 2, { button: 'right' });
          await app.send('frame');
        }
      }
      const tabs = (await app.state()).tabs.length;
      await app.key('Ctrl+W');
      const asked = await app.waitFor((x) => x.ask, { timeout: 2000 }).then(() => true).catch(() => false);
      if (!asked) return this.sync(); // 未保存でなければ確認なしで閉じる（このときはタブが減る）
      await app.click('ask:キャンセル');
      const closed = await app.waitFor((x) => !x.ask, { timeout: 2000 }).then(() => true).catch(() => false);
      if (!closed) fail('ポップアップを出したまま確認の画面を出すと、「キャンセル」で確認が閉じない（ポップアップが確認の上に残った）');
      if ((await app.state()).tabs.length !== tabs) fail('確認で「キャンセル」を押したのに、タブが閉じた');
      return this.sync();
    }
    if (kind === 'cellEdit') {
      const end = r.pick(['otherCell', 'outside', 'Enter', 'Tab', 'lock', 'Escape']);
      // 打った後に、ほかのアプリが表のメモを書き換えるか（待たせた読み直しの印。cases/cell-reload-mark）
      const rewrite = r.float() < 0.4;
      // セルに字を打たず、開いただけでやめるか（字を打つと、古い作りでもどの終わり方で印が外れ、印が残る並びが出なかった）
      const typed = r.float() < 0.6;
      const cellAt = r.float();
      const otherAt = r.float();
      if (this.model['表'] && (!s.doc || this.titleOf(s.doc.file) !== '表')) {
        this.log('open', '開く「表」（セルの編集のため）');
        await this.open('表');
        s = await app.state();
      }
      let cells = Object.entries(s.editing?.cells ?? {});
      if (!cells.length && s.doc) {
        await app.select(s.doc.text.length);
        await app.send('frame');
        cells = Object.entries((await app.state()).editing?.cells ?? {});
      }
      // リンク・タグのあるセルは、押すとそのメモを開く（セルの編集にならない）ので、押す先にしない
      const srcLines = ((await app.state()).doc?.text ?? '').split('\n');
      const cellText = (k) => {
        const [line, col] = k.split(':').map(Number);
        return (srcLines[line] ?? '').split('|').slice(1, -1)[col] ?? '';
      };
      cells = cells.filter(([k]) => !/\[\[|#|https?:/.test(cellText(k)));
      if (cells.length < 2) return;
      const mark = `セ${this.ops.length}`;
      const pick = (f) => cells[Math.min(cells.length - 1, Math.floor(f * cells.length))];
      const [key, c] = pick(cellAt);
      let other = pick(otherAt);
      if (other[0] === key) other = cells.find(([k]) => k !== key);
      this.log(kind, `セル ${key} ${typed ? `で「${mark}」を打つ` : 'を開くだけ'}${rewrite ? ' → ほかのアプリが書き換え' : ''} → ${end}${end === 'lock' ? ' → 本文で打って別のセルを Esc' : ''}`);
      await app.clickAt(c[0] + c[2] / 2, c[1] + c[3] / 2);
      await app.send('frame');
      if (!(await app.state()).editing?.cell) return this.sync();
      if (typed) {
        await app.key('End');
        await app.type(mark);
      }
      if (rewrite && this.model['表']) {
        // ほかのアプリが、頭に 1 行足して書き換える。セルの編集中なので、本文は置き換えず帯を出す（待たせた読み直しの印）
        const m = this.model['表'];
        m.disk = `外${this.ops.length}\n${m.disk}`;
        app.write(m.rel, fileOf(m));
        await app.waitFor((x) => x.files?.outdated, { timeout: EXTERNAL_TIMEOUT }).catch(() => {});
        // 帯が出ると本文が下へずれるので、押す先のセルの枠を読み直す（古い枠のままだと、帯の「読み直す」を押しうる）
        await app.send('frame');
        const fresh = (await app.state()).editing?.cells ?? {};
        if (fresh[other[0]]) other = [other[0], fresh[other[0]]];
      }
      if (end === 'otherCell') {
        const o = other[1];
        await app.clickAt(o[0] + o[2] / 2, o[1] + o[3] / 2);
      } else if (end === 'outside') {
        const t = (await app.state()).doc?.text ?? '';
        const p = await app.point(t.length);
        if (p) await app.clickAt(p.x + 1, p.y + p.h / 2);
      } else if (end === 'lock') {
        await app.key('Ctrl+Shift+E');
        await app.send('frame');
        await app.key('Ctrl+Shift+E');
      } else await app.key(end);
      await app.send('frame');
      const after = await app.state();
      const has = after.doc?.text.includes(mark);
      // 同じセルをまだ編集している（押した所が罫線の上で、別のセルにならなかったなど）なら、打った字は入力欄にある
      const open = after.editing?.cell && `${after.editing.cell.line}:${after.editing.cell.col}` === key;
      if (typed && end !== 'Escape' && !has && !open) fail(`セル ${key} に打った「${mark}」が、${end} でやめた後に本文に無い（打った字が消えた）`);
      if (end === 'Escape' && has) fail(`セル ${key} に打った「${mark}」が、Esc でやめたのに本文に入った`);
      // 次の操作のために、開いているセルの編集（Enter・Tab・別のセルで移った先）を閉じる。変えていないので本文は変わらない
      if (after.editing?.cell) await app.key('Escape');
      if (end === 'lock') {
        // 閲覧専用の切り替えで終わった後（窓の無い所からの確定）に、本文の尻で打ち、別のセルを開いて変えずに Esc でやめる。
        //   待たせた読み直しの印が残っていると、ここで帯を出さずに読み直しを当て、打った字（本文・セル）を黙って消した
        //   （cases/cell-reload-mark の A・B。f4819d00 で直した）
        const body = `本${this.ops.length}`;
        const t = (await app.state()).doc?.text ?? '';
        await app.select(t.length);
        await app.type(body);
        await app.send('frame');
        const now = Object.entries((await app.state()).editing?.cells ?? {}).find(([k]) => k !== key) ?? other;
        await app.clickAt(now[1][0] + now[1][2] / 2, now[1][1] + now[1][3] / 2);
        await app.send('frame');
        if ((await app.state()).editing?.cell) await app.key('Escape');
        await app.send('frame');
        const fin = (await app.state()).doc?.text ?? '';
        if (!fin.includes(body)) fail(`閲覧専用の切り替えの後に本文で打った「${body}」が、別のセルを Esc でやめた後に消えた（待たせた読み直しの印が残った）`);
        if (typed && !fin.includes(mark)) fail(`セル ${key} に打った「${mark}」が、閲覧専用の切り替えの後、別のセルを Esc でやめた後に消えた`);
      }
      return this.sync();
    }
    if (kind === 'tableMenu') {
      const between = r.pick(['Ctrl+Z', 'Ctrl+Y', 'type', 'none']);
      const pick = r.float();
      const cellAt = r.float();
      let cells = Object.values(s.editing?.cells ?? {});
      // 表のあるメモ（見本の「表」）でなければ、開く
      if (this.model['表'] && (!s.doc || this.titleOf(s.doc.file) !== '表')) {
        this.log('open', '開く「表」（表のメニューのため）');
        await this.open('表');
        s = await app.state();
      }
      // カーソルが表の中なら、表は記号の表示なので、カーソルを本文の尻へ置いて、表を描いた形にする
      if (!cells.length && s.doc) {
        await app.select(s.doc.text.length);
        await app.send('frame');
        cells = Object.values((await app.state()).editing?.cells ?? {});
      }
      if (!cells.length) return;
      const c = cells[Math.min(cells.length - 1, Math.floor(cellAt * cells.length))];
      this.log(kind, `表のメニュー → ${between} → 項目 ${pick.toFixed(2)}`);
      await app.clickAt(c[0] + c[2] / 2, c[1] + c[3] / 2, { button: 'right' });
      await app.send('frame');
      const items = (await app.elements('table-menu')).filter((e) => e.visible && /^table-menu-\d+$/.test(e.id));
      if (!items.length) return this.sync();
      if (between === 'type') {
        // 表より前の字を 2 バイトずらす（本文の頭に 1 行足す。表は表のまま）
        await this.focusEditor(await app.state());
        await app.select(0);
        await app.type('a\n');
      } else if (between !== 'none') await app.key(between);
      await this.sync();
      const it = items[Math.min(items.length - 1, Math.floor(pick * items.length))].visible;
      await app.clickAt(it[0] + 5, it[1] + it[3] / 2);
      await app.send('frame');
      // メニューが閉じていれば、押した所は本文の上になる。開いたままの窓（ほかの窓）が出ていれば閉じる
      if ((await app.state()).modal) await app.key('Escape');
      return this.sync();
    }
    if (kind === 'cursor') {
      const ratio = r.float();
      this.log(kind, `カーソル ${ratio.toFixed(2)}`);
      await app.select(Math.round(ratio * s.doc.text.length));
      return;
    }
    if (kind === 'save') {
      this.log(kind, `保存（${active}）`);
      await app.key('Ctrl+S');
      const m = model[active];
      m.text = (await app.state()).doc?.text ?? m.text;
      const want = m.fm === null ? m.text : `---\n${m.fm}\n---\n${m.text}`;
      await app.waitFile(m.rel, (t) => t === want, { timeout: 5000 }).catch(async () => {
        // 保存の列の状態も出す（書かれない道を、その時の列で確かめる。R162 の 3）
        const queue = (await app.state()).queue;
        fail(`「${active}」を保存したのに、ファイルが編集欄の本文と同じにならない\n  編集欄: ${JSON.stringify(want)}\n  ファイル: ${JSON.stringify(app.exists(m.rel) ? app.file(m.rel) : null)}\n  保存の列: ${JSON.stringify(queue)}`);
      });
      m.disk = m.text;
      return;
    }
    if (kind === 'probe') {
      this.log(kind, 'Ctrl+P・Ctrl+Shift+P・Ctrl+, が開くか');
      return this.probe();
    }
    if (kind === 'restart') {
      this.log(kind, '再起動');
      const before = await this.visible();
      // 保存していない本文が、下書きかファイルに書かれるのを待ってから終了する（下書きは入力の少し後に書く）
      const drafts = () => {
        try {
          return (app.appFile('ui-state.json').drafts ?? []).map((d) => d.body);
        } catch {
          return [];
        }
      };
      const unsaved = titles.filter((t) => model[t].text !== model[t].disk);
      await waitUntil(() => unsaved.every((t) => drafts().includes(model[t].text)), { timeout: 8000 }).catch(() =>
        fail(`保存していない本文が、下書きとして書かれない（${unsaved.join('・')}）`),
      );
      // 再起動の前に未保存だったタブ（既知の「未保存のタブが左のペインへ移る」の見分けに使う）
      const unsavedFiles = new Set(unsaved.map((t) => model[t].file));
      const restartAt = Date.now();
      await app.restart();
      this.errorsSeen = 0;
      // 再起動の前後で、見えている物（サイドバー・情報パネル・分割・タブ・選択中のタブ）が同じ
      const after = await this.visible();
      // ただし、タブの無いペインは、再起動で閉じる（Electron 版 nav.js 324 行「タブが残らなかったペインは閉じる」。種 23）。
      // そのときは、分割が閉じて、タブのあるペインだけ（左・操作中）になるのを正しいとする
      const otherTabs = before.もう一方のペインのタブ ?? [];
      if (before.分割 && (!before.タブ.length || !otherTabs.length)) {
        const kept = before.タブ.length ? before.タブ : otherTabs;
        Object.assign(before, {
          分割: false,
          タブ: kept,
          もう一方のペインのタブ: null,
          操作中のペインが左: true,
          選択中のタブ: before.タブ.length ? before.選択中のタブ : after.選択中のタブ,
        });
      }
      const diff = Object.keys(before).filter((k) => JSON.stringify(before[k]) !== JSON.stringify(after[k]));
      const paneKeys = ['タブ', 'もう一方のペインのタブ', '分割', '選択中のタブ', '操作中のペインが左'];
      const allTabs = (v) => [...v.タブ, ...(v.もう一方のペインのタブ ?? [])].map((f) => f.replace('（ピン）', '')).sort();
      // 既知の不具合（種 2 の 379 回目・種 3 の 6091 回目）: この起動で作ったメモを、作ってから 3 秒ほどのうちに再起動すると、
      // そのタブが戻らない（右のペインなら分割ごと消える）。両方のペインから消えたのが作ったメモだけなら、数えて続ける
      const lost = allTabs(before).filter((f) => !allTabs(after).includes(f));
      const gained = allTabs(after).filter((f) => !allTabs(before).includes(f));
      // 作ってから 10 秒より短いうちに再起動したメモ（3 秒ほどで起きなくなる。重い PC の分を見込む）
      const fresh = (f) => this.createdAt[f] !== undefined && restartAt - this.createdAt[f] < 10_000;
      // 未保存の（下書きから戻す）タブが再起動で左のペインへ移る不具合（種 2 の 1248 回目・種 7 の 452 回目。R123）は直したので、
      //   既知として数えるのをやめた（2026-12-01）。下の onlyMoved・movedKeys は、その見分けに使っていた物
      // 前の既知の不具合（種 2 の 1248 回目）: 未保存の（下書きから戻す）タブは、再起動で左のペインへ移る。
      // 両方のペインを合わせたタブが同じで、ペインが変わったタブがどれも再起動の前に未保存（か作ったばかり）だったなら、数えて続ける。
      // 分割が消えた・選択中のタブが変わった（動いたタブのほかの）違いは、既知にしない
      const paneOf = (v) => new Map([...v.タブ.map((f) => [f.replace('（ピン）', ''), 'cur']), ...(v.もう一方のペインのタブ ?? []).map((f) => [f, 'other'])]);
      const [pb, pa] = [paneOf(before), paneOf(after)];
      const movedTabs = [...pb.keys()].filter((f) => pa.has(f) && pa.get(f) !== pb.get(f));
      const onlyMoved = !lost.length && !gained.length && movedTabs.length > 0 && movedTabs.every((f) => unsavedFiles.has(f) || fresh(f));
      // 右のペインのタブがどれも動いた（未保存で左へ移った）なら、右のペインが空になって分割も消える（種 13 の 143 回目）
      const otherEmptied = (before.もう一方のペインのタブ ?? []).length > 0 && (before.もう一方のペインのタブ ?? []).every((f) => movedTabs.includes(f)) && !after.もう一方のペインのタブ;
      const movedKeys = ['タブ', 'もう一方のペインのタブ', ...(movedTabs.includes(before.選択中のタブ) ? ['選択中のタブ'] : []), ...(otherEmptied ? ['分割', '操作中のペインが左'] : [])];
      // 既知の不具合（種 21・22）: 右のペインを操作中に分割を閉じると、そのあとの再起動で、選んでいるタブが右のペインのものに戻る。
      // 前の再起動から後に、右のペインで分割を閉じていて、違いが選んでいるタブだけなら、数えて続ける
      const closedSplit = this.splitClosedFromRight;
      this.splitClosedFromRight = false;
      if (diff.length && closedSplit && diff.every((k) => k === '選択中のタブ')) {
        this.hitKnown('右のペインで分割を閉じた後の再起動で、選んでいるタブが変わる');
      } else if (diff.length && lost.length && !gained.length && lost.every(fresh) && diff.every((k) => paneKeys.includes(k))) {
        this.hitKnown('この起動で作ったメモを作ってすぐ再起動すると、タブが戻らない');
      } else if (diff.length) fail(`再起動の前後で、見えている物が違う（${diff.map((k) => `${k}: ${JSON.stringify(before[k])} → ${JSON.stringify(after[k])}`).join('、')}）`);
      // 再起動の後も、Ctrl+P・Ctrl+Shift+P・Ctrl+, が開く
      await this.probe();
      // 再起動したら、保存していない本文も、保存した本文も、そのまま戻る
      for (const t of titles) await this.open(t, { timeout: 8000 });
      return;
    }
    if (kind === 'external') {
      // ほかのアプリが、編集していないメモ（タブで未保存でないもの）のファイルを書き換える
      const dirtyFiles = new Set(s.tabs.filter((x) => x.dirty).map((x) => x.file));
      const cands = titles.filter((t) => model[t].text === model[t].disk && !dirtyFiles.has(model[t].file));
      if (!cands.length) return;
      const t = r.pick(cands);
      const m = model[t];
      m.disk = `${m.disk}外の追記 ${this.ops.length}\n`;
      m.text = m.disk;
      this.log(kind, `ほかのアプリで書き換え「${t}」`);
      app.write(m.rel, fileOf(m));
      return this.open(t, { timeout: EXTERNAL_TIMEOUT });
    }
    if (kind === 'prefs') {
      // 1 項目か、標準の配色の 1 つ（そのテーマにして当てる）
      if (r.float() < 0.15) {
        const p = r.pick(PRESETS);
        this.log(kind, `配色 ${p.name}（${p.theme}）`);
        return this.setPrefs({ theme: p.theme, mdColors: { [p.theme]: p.colors } });
      }
      const [name, values] = r.pick(PREF_CHOICES);
      const value = r.pick(values);
      this.log(kind, `設定 ${name}=${value}`);
      return this.setPrefs({ [name]: value });
    }
    if (kind === 'userPrefs') {
      // ユーザーの設定の組をまとめて当てる（テーマと、その標準の配色は無作為）
      const p = r.pick(PRESETS);
      this.log(kind, `ユーザーの設定の組（${p.theme}・${p.name}）`);
      return this.setPrefs({
        theme: p.theme,
        mdColors: { [p.theme]: p.colors },
        shape: 'block',
        windowGlass: true,
        alwaysShowMarks: true,
        formatBar: true,
        lineNumbers: true,
        docFont: 'noto-sans',
        docFontLatin: '0xproto',
        uiFont: 'noto-sans',
        uiFontLatin: '0xproto',
      });
    }
    if (kind === 'rename') return this.rename(s, active);
    if (kind === 'move') return this.move(active);
    if (kind === 'folderRename') return this.folderRename(s);
    if (kind === 'folderDelete') return this.folderDelete(s);
    if (kind === 'zoom') {
      const step = r.pick([1, -1, 0]);
      this.log(kind, `本文の倍率 ${step}`);
      await app.zoom(step);
      return;
    }
    if (kind === 'tab') {
      const key = r.pick(['Ctrl+Tab', 'Ctrl+Shift+Tab', 'Ctrl+1', 'Ctrl+9', 'Alt+ArrowLeft', 'Alt+ArrowRight', 'Ctrl+Alt+ArrowLeft', 'Ctrl+Alt+ArrowRight']);
      this.log(kind, `タブ ${key}`);
      await app.key(key);
      return;
    }
    if (kind === 'close') {
      if (!s.tabs.length) return;
      this.log(kind, `タブを閉じる（${active ?? '題なし'}）`);
      await app.key('Ctrl+W');
      const after = await app.waitFor((x) => x.ask || x.tabs.length < s.tabs.length || x.doc?.file !== s.doc?.file, { message: 'タブが閉じず、確認の画面も出ない' }).catch(() => null);
      if (after?.ask) {
        const discard = r.float() < 0.5;
        const label = discard ? '破棄して閉じる' : 'キャンセル';
        this.ops[this.ops.length - 1] += ` → ${label}`;
        if (!after.ask.buttons.includes(label)) fail(`未保存のタブを閉じる確認に「${label}」が無い: ${JSON.stringify(after.ask)}`);
        await app.click(`ask:${label}`);
        await app.waitFor((x) => !x.ask, { message: '確認の画面が閉じない' });
        if (discard && active) model[active].text = model[active].disk;
      }
      return;
    }
    if (kind === 'drag') return this.drag(s);
    if (kind === 'rapidTab') {
      const tabs = (await app.elements('tab-')).filter((e) => /^tab-[lr]-\d+$/.test(e.id) && e.visible && e.visible[2] > 4);
      if (!tabs.length) return;
      const t = r.pick(tabs);
      const times = r.pick([2, 3]);
      this.log(kind, `タブ ${t.id} を描き直しを待たずに ${times} 回押す`);
      const [x, y] = center({ x: t.visible[0], y: t.visible[1], w: t.visible[2], h: t.visible[3] });
      for (let i = 0; i < times; i++) {
        await app.mouse('down', x, y, { refresh: false });
        await app.mouse('up', x, y, { refresh: false });
      }
      return;
    }
    if (kind === 'divider') {
      if (!Array.isArray(s.other_tabs)) return;
      const [x, y] = center(await app.target('#pane-divider'));
      if (r.float() < 0.2) {
        this.log(kind, '仕切りをダブルクリックして半分ずつに戻す');
        await app.click('#pane-divider', { clicks: 2 });
        return;
      }
      const ratio = r.pick([0.15, 0.3, 0.5, 0.7, 0.85]);
      const main = await app.target('#main');
      const tx = main.x + main.w * ratio;
      this.log(kind, `仕切りを ${ratio} の所へ運ぶ`);
      await app.mouse('move', x, y);
      await app.mouse('down', x, y);
      await app.mouse('move', x + (tx > x ? 4 : -4), y);
      await app.mouse('move', tx, y);
      await app.mouse('up', tx, y);
      return;
    }
    if (kind === 'resize') {
      const [w, h] = [r.pick([560, 760, 1000, 1280, 1600]), r.pick([600, 800])];
      this.log(kind, `窓の大きさを ${w}×${h} にする`);
      await app.resize(w, h);
      return;
    }
    if (kind === 'split') {
      const how = r.pick(['Ctrl+\\', '分割を閉じる', 'Ctrl+Alt+ArrowRight']);
      this.log(kind, `分割 ${how}`);
      if (how === '分割を閉じる') {
        // 右のペインを操作中に閉じたか（既知の不具合: そのあとの再起動で、選んでいるタブが右のペインのものに戻る）
        const fromRight = s.active_left === false;
        if ((await this.command(how, { optional: true })) && fromRight) this.splitClosedFromRight = true;
      } else await app.key(how);
      return;
    }
    if (kind === 'search') {
      const q = r.pick(['本文', 'タグ', 'あ', 'zzz', '#']);
      this.log(kind, `検索 ${JSON.stringify(q)}`);
      await app.key('Ctrl+Shift+F');
      await app.type(q);
      // 結果を出している間の、一覧の約束（行の並び・字・件数。searchlist.mjs）。ときどき少し流してから見る
      if (r.float() < 0.5) await app.wheel('#side-blank', r.pick([3, 10, 30]));
      for (let i = 0; i < 2; i++) await app.send('frame');
      const list = await searchListProblems(app);
      if (list.length) fail(`検索の結果の一覧の約束が破れた: ${list.join(' / ')}`);
      await app.key('Escape');
      return;
    }
    if (kind === 'find') {
      if (!s.doc) return;
      const q = r.pick(['目印', '文', 'の', '項目', 'zzz']);
      const steps = r.pick([0, 1, 2, -1, -2]);
      this.log(kind, `本文の中を検索 ${JSON.stringify(q)}（${steps >= 0 ? `次へ ${steps}` : `前へ ${-steps}`} 回）`);
      await this.focusEditor(s);
      await app.key('Ctrl+F');
      await app.key('Ctrl+A');
      await app.type(q);
      for (let i = 0; i < Math.abs(steps); i++) await app.key(steps > 0 ? 'Enter' : 'Shift+Enter');
      for (let i = 0; i < 3; i++) await app.send('frame');
      // 選んだ当たりが見えている・件数の字が合う（searchlist.mjs）
      const p = await findProblems(app);
      if (p.length) fail(`本文の中の検索の約束が破れた: ${p.join(' / ')}`);
      await app.key('Escape');
      return;
    }
    if (kind === 'palette') {
      const q = r.pick(['', 'メモ', 'テーマ', 'zzz']);
      this.log(kind, `パレット ${JSON.stringify(q)} を開いて閉じる`);
      await app.key('Ctrl+Shift+P');
      await app.waitFor((x) => x.quick !== null, { message: 'パレットが開かない' });
      if (q) await app.type(q);
      await app.key('Escape');
      await app.waitFor((x) => x.quick === null, { message: 'パレットが Escape で閉じない' });
      return;
    }
    if (kind === 'settings') {
      this.log(kind, '設定を開いて閉じる');
      await app.key('Ctrl+,');
      await app.waitFor((x) => x.settings, { message: '設定が開かない' });
      await app.key('Escape');
      await app.waitFor((x) => !x.settings, { message: '設定が Escape で閉じない' });
      return;
    }
    if (kind === 'status') {
      if (s.doc.locked) return;
      const label = r.float() < 0.2 ? 'このメモのステータスを外す' : `このメモのステータス: ${r.pick(STATUSES)}`;
      this.log(kind, `${label}（${active}）`);
      const m = model[active];
      await this.waitListed(m.file);
      // 今と同じステータスの項目と、ステータスの無いメモの「外す」は出ない（Electron 版の statusedit.js 59〜60 行と同じ）
      if (!(await this.command(label, { optional: true }))) return;
      // ステータスはファイルへ書く（編集中の本文は変えず、ファイルの本文も変えない）。書くのは保存のスレッドで、同じメモの
      //   保存を書いている間は書き終えてから（R162 の 3）。なので、本文だけでなく、頼んだステータスが frontmatter に入るまで待つ
      //   （本文だけを待つと、書く前の frontmatter を控えに写し、次の保存の確かめで食い違う）
      const want = m.disk;
      const wantKey = label.endsWith('外す') ? null : STATUS_KEYS[label.split(': ')[1]];
      const statusOf = (t) => (t ?? '').match(/^---\n([\s\S]*?)\n---\n/)?.[1].match(/^status:\s*(\S+)/m)?.[1] ?? null;
      const ok = (t) => (t ?? '').replace(/^---\n[\s\S]*?\n---\n/, '') === want && statusOf(t) === wantKey;
      await app.waitFile(m.rel, ok, { timeout: 5000 }).catch(() => fail(`ステータスを変えたら、ファイルの本文が変わった\n  控え: ${JSON.stringify(want)}\n  ファイル: ${JSON.stringify(app.file(m.rel))}`));
      const fm = app.file(m.rel).match(/^---\n([\s\S]*?)\n---\n/);
      m.fm = fm ? fm[1] : null;
      const shown = (await app.state()).doc?.text;
      if (shown !== m.text) fail(`ステータスを変えたら、編集中の本文が変わった\n  控え: ${JSON.stringify(m.text)}\n  出た: ${JSON.stringify(shown)}`);
      return;
    }
    if (kind === 'lock') {
      this.log(kind, `閲覧専用の切り替え（${active}）`);
      await app.key('Ctrl+Shift+E');
      return;
    }
    if (kind === 'panels') {
      const key = r.pick(['Ctrl+Shift+B', 'Ctrl+Shift+O']);
      this.log(kind, `パネル ${key}`);
      await app.key(key);
      return;
    }
    if (kind === 'new') {
      // 題は、ほかの題の前半にならない形にする（Ctrl+P は前方一致どうしを最近開いた順に並べるので、「新しい2」で「新しい23」が先に来る。
      // Electron 版の palette.js 134〜143 行と同じ）
      const title = `新しい${++this.newCount}番`;
      this.log(kind, `新規メモ「${title}」`);
      await app.key('Ctrl+N');
      await app.waitFor((x) => x.doc && x.focus === 'editor', { message: '新しいメモの本文にフォーカスが来ない' });
      await app.type(title);
      await app.key('Enter');
      await app.type('新しい本文');
      await app.key('Ctrl+S');
      // 保存先は、そのとき選んでいるフォルダ（開いていたメモのフォルダなど）なので、できたファイルの場所を読む
      const after = await app.waitFor((x) => x.doc?.file?.endsWith(`/${title}.md`) && !x.doc.dirty, { message: `保存して「${title}.md」にならない` });
      const rel = after.doc.file.slice('vault/'.length);
      model[title] = { rel, file: after.doc.file, fm: null, disk: after.doc.text, text: after.doc.text };
      this.createdAt[after.doc.file] = Date.now();
      if (app.file(rel) !== after.doc.text) fail(`新しいメモのファイルが本文と違う: ${JSON.stringify(app.file(rel))}`);
      return;
    }
    if (kind === 'ctxDelete' || kind === 'ctxOpen') return this.contextMenu(kind, s);
    if (kind === 'delete') {
      if (titles.length <= 3 || s.doc.locked) return;
      const m = model[active];
      this.log(kind, `削除「${active}」`);
      await this.waitListed(m.file);
      await this.command('このメモを削除');
      const x = await app.waitFor((x) => x.ask || !x.rows.includes(`memo:${m.file}`), { message: '削除の確認か、一覧から消える' });
      if (x.ask) await app.click(`ask:${x.ask.buttons[0]}`);
      await app.waitFor((x) => !x.ask && !x.memos.some((mm) => mm.file === m.file), { message: `「${active}」が一覧から消えない` });
      if (app.exists(m.rel)) fail(`削除した「${active}」のファイルが残っている`);
      delete model[active];
      return;
    }
    fail(`知らない操作: ${kind}`);
  }

  // 設定を変える（記号を常に見せるかなど、約束の見方が変わる項目を覚えておく）
  async setPrefs(p) {
    Object.assign(this.prefs, p);
    await this.app.setPrefs(p);
  }

  // 両方のペインのタブ（ファイル。並べ替えたもの）
  async allTabs() {
    const s = await this.app.state();
    return [...s.tabs.map((t) => t.file), ...(s.other_tabs ?? [])].sort();
  }

  // 読み直しの途中にする（ステータスを変えて、ファイルの書き込みと読み直しを起こし、待たずに次へ）。半分の割合で
  async maybeMidReload(active) {
    if (this.r.float() < 0.5 || this.app.crashed()) return '';
    const label = `このメモのステータス: ${this.r.pick(STATUSES)}`;
    await this.waitListed(this.model[active].file);
    if (!(await this.command(label, { optional: true }))) return '';
    return `（${label} の直後）`;
  }

  // 名前の変更・移動の後に、タブが勝手に閉じていない（変えたメモのタブは、新しい場所のタブになる）
  async tabsKept(before, from, to, what) {
    const want = before.map((f) => (f === from ? to : f)).sort();
    const got = await this.allTabs();
    if (JSON.stringify(got) !== JSON.stringify(want)) {
      fail(`${what}の後に、タブが変わった（閉じた・増えた）\n  期待: ${JSON.stringify(want)}\n  実際: ${JSON.stringify(got)}`);
    }
  }

  // 開いているメモの名前を変える（パレットの「このメモの名前を変更」。題の欄に打つ）。読み直しの途中のこともある
  async rename(s, active) {
    const { app, model } = this;
    const m = model[active];
    if (s.doc.locked) return;
    const title = `改名${++this.renameCount}番`;
    this.log('rename', `名前の変更「${active}」→「${title}」`);
    // 未保存の変更があると、名前の変更は「保存してから名前を変えてください」と断る（rename.rs の rename_memo。jade-rs の作り。
    // Electron 版にはパレットの名前の変更が無い）。先に保存する
    if (s.doc.dirty) {
      this.ops[this.ops.length - 1] += '（先に保存）';
      await app.key('Ctrl+S');
      await app.waitFor((x) => !x.doc?.dirty, { message: '名前を変える前の保存が終わらない' });
      m.text = (await app.state()).doc.text;
      m.disk = m.text;
    }
    const mid = await this.maybeMidReload(active);
    this.ops[this.ops.length - 1] += mid;
    const before = await this.allTabs();
    await this.waitListed(m.file);
    await this.command('このメモの名前を変更');
    await app.key('Ctrl+A');
    await app.type(title);
    await app.key('Enter');
    const file = `${m.file.slice(0, m.file.lastIndexOf('/'))}/${title}.md`;
    await app.waitFor((x) => x.doc?.file === file || x.ask, { message: `名前が「${title}」にならない` });
    // ほかのメモに [[古い名前]] があると、書き換えるかを聞く（app/rename.rs の confirm_link_rewrite）。書き換えるとほかのメモの
    // ファイルが変わるので、控えに未保存のメモが無いときだけ書き換え、控えをファイルから読み直す
    const asked = (await app.state()).ask;
    if (asked) {
      const clean = Object.values(this.model).every((x) => x.text === x.disk);
      const label = clean && this.r.float() < 0.5 ? 'リンクを書き換える' : 'そのままにする';
      this.ops[this.ops.length - 1] += `（リンクの確認 → ${label}）`;
      if (!asked.buttons.includes(label)) fail(`リンクの書き換えの確認に「${label}」が無い: ${JSON.stringify(asked)}`);
      await app.click(`ask:${label}`);
      await app.waitFor((x) => !x.ask && x.doc?.file === file, { message: `名前が「${title}」にならない（リンクの確認の後）` });
      if (label === 'リンクを書き換える') {
        this.kind = 'renameLinks';
        // 書き換えた後、どのメモのファイルにも [[古い名前]] が残らない（書き換えはディスクに書く。読み直しを少し待つ）
        await waitUntil(() => Object.values(this.model).every((x) => !this.app.exists(x.rel) || !this.app.file(x.rel).includes(`[[${active}]]`)), { timeout: 5000 }).catch(() =>
          fail(`リンクを書き換えたのに、[[${active}]] が残っているメモがある`),
        );
        for (const [t, x] of Object.entries(this.model)) {
          if (t === active || !this.app.exists(x.rel)) continue;
          const text = this.app.file(x.rel);
          const fm = text.match(/^---\n([\s\S]*?)\n---\n/);
          x.fm = fm ? fm[1] : null;
          x.disk = fm ? text.slice(fm[0].length) : text;
          x.text = x.disk;
        }
      }
    }
    await this.tabsKept(before, m.file, file, '名前の変更');
    this.relocate(active, title, file);
  }

  // 開いているメモを、一覧の右クリックの「ファイルを移動」で、箱と Vault の間で移す。一覧の行が見えていなければ何もしない
  // フォルダ「棚」と「棚2」を行き来して名前を変える（「箱」は移動の行き先なので変えない）。開いているメモが中にあって未保存なら、
  //   半分の割合で、名前を変える直前に Ctrl+S を押し、書き終えるのを待たずに名前を変える（待っている保存と名前の変更の順）
  async folderRename(s) {
    const { app, model } = this;
    const from = Object.values(model).some((m) => m.rel.startsWith('棚/')) ? '棚' : Object.values(model).some((m) => m.rel.startsWith('棚2/')) ? '棚2' : null;
    if (!from || s.doc?.locked) return;
    const to = from === '棚' ? '棚2' : '棚';
    const row = `row:dir:vault/${from}`;
    if (!(await this.rowInList(row))) return;
    const inside = Object.entries(model).filter(([, m]) => m.rel.startsWith(`${from}/`));
    const open = inside.find(([, m]) => m.file === s.doc?.file);
    let saved = '';
    if (open && s.doc.dirty && this.r.float() < 0.5) {
      await app.key('Ctrl+S');
      open[1].text = s.doc.text;
      open[1].disk = s.doc.text;
      saved = `（直前に「${open[0]}」を Ctrl+S）`;
    }
    this.log('folderRename', `フォルダの名前の変更 ${from} → ${to}${saved}`);
    await app.rightClick(row);
    await app.click('menu:名前を変更');
    await app.waitFor((x) => x.tree_input, { message: 'フォルダの名前を変える欄が出ない' });
    await app.key('Ctrl+A');
    await app.type(to);
    await app.key('Enter');
    for (const [, m] of inside) {
      m.rel = `${to}${m.rel.slice(from.length)}`;
      m.file = `vault/${m.rel}`;
    }
    await waitUntil(() => !app.exists(from) && inside.every(([, m]) => app.exists(m.rel)), { timeout: 10000 }).catch(() =>
      fail(`フォルダの名前を変えたのに、${from} が残る・作り直された、か、${to} にメモが無い（${from}: ${app.exists(from)}）`),
    );
  }

  // 外で作ったフォルダ「仮」のメモを開いて打ち、Ctrl+S を押してすぐ（書き終えるのを待たずに）フォルダを削除する。
  //   消したフォルダが作り直されない・保存した中身ごとごみ箱へ移る（控えのメモには入れない、使い捨てのフォルダ）
  async folderDelete(s) {
    const { app } = this;
    if (s.doc?.locked) return;
    const n = (this.tempFolders = (this.tempFolders ?? 0) + 1);
    const dir = `仮${n}`;
    app.write(`${dir}/捨てる.md`, '# 捨てる\n');
    await app.waitFor((x) => x.memos.some((m) => m.file === `vault/${dir}/捨てる.md`), { timeout: EXTERNAL_TIMEOUT, message: `外で作った ${dir} が一覧に出ない` });
    this.log('folderDelete', `フォルダ ${dir} のメモを保存してすぐ、フォルダを削除`);
    await app.openMemo('捨てる', `vault/${dir}/捨てる.md`);
    await app.setDoc(`# 捨てる\n保存してすぐ消す ${n}\n`, 0);
    await app.key('Ctrl+S');
    if (!(await this.rowInList(`row:dir:vault/${dir}`))) {
      await app.waitFor((x) => !x.doc?.dirty, { timeout: 10000, message: '保存が終わらない' });
      return;
    }
    await app.rightClick(`row:dir:vault/${dir}`);
    await app.click('menu:フォルダを削除');
    const x = await app.waitFor((x) => x.ask, { message: 'フォルダの削除の確認が出ない' });
    await app.click(`ask:${x.ask.buttons[0]}`);
    await waitUntil(() => app.trashed().includes(dir), { timeout: 10000 }).catch(() => fail(`フォルダ ${dir} がごみ箱へ移らない`));
    await new Promise((r) => setTimeout(r, 1500));
    if (app.exists(dir)) fail(`消したフォルダ ${dir} が作り直された`);
    const trashed = join(app.appData, 'jade-gpui', 'e2e-trash', dir, '捨てる.md');
    if (!existsSync(trashed) || !readFileSync(trashed, 'utf8').includes(`保存してすぐ消す ${n}`)) fail(`ごみ箱へ移した ${dir} に、保存した中身が無い`);
  }

  async move(active) {
    const { app, model } = this;
    const m = model[active];
    const row = `row:memo:${m.file}`;
    // 閲覧専用のタブのメモは移せない（「閲覧専用のタブのメモは移せません」と断る。名前の変更と同じく、閲覧専用なら何もしない）
    if ((await app.state()).doc?.locked) return;
    if (!(await this.rowInList(row))) return;
    const dest = m.file.startsWith('vault/箱/') ? 'vault' : '箱';
    this.log('move', `移動「${active}」→ ${dest}`);
    const mid = await this.maybeMidReload(active);
    this.ops[this.ops.length - 1] += mid;
    // 未保存の変更があると、移動は「保存してから移してください」と断る（jade-rs の作り。Electron 版の editor.js 290 行の
    // moveMemo は、保存した中身のファイルを移す。違いは親へ知らせた）。先に保存する
    if ((await app.state()).doc?.dirty) {
      this.ops[this.ops.length - 1] += '（先に保存）';
      await app.key('Ctrl+S');
      await app.waitFor((x) => !x.doc?.dirty, { message: '移す前の保存が終わらない' });
      m.text = (await app.state()).doc.text;
      m.disk = m.text;
    }
    if (!(await this.rowInList(row))) return;
    const before = await this.allTabs();
    await app.rightClick(row);
    await app.waitFor((x) => x.targets['menu:ファイルを移動'], { message: 'メニューに「ファイルを移動」が無い' });
    await app.click('menu:ファイルを移動');
    const key = await waitUntil(async () => Object.keys((await app.state()).targets).find((k) => k.startsWith('menu:') && k.replace(/^menu:　*/, '') === dest), { message: `移動先に「${dest}」が無い` });
    await app.click(key);
    const name = m.file.slice(m.file.lastIndexOf('/') + 1);
    const file = dest === 'vault' ? `vault/${name}` : `vault/箱/${name}`;
    await app.waitFor((x) => x.memos.some((mm) => mm.file === file) && !x.memos.some((mm) => mm.file === m.file), { message: `「${file}」へ移らない` });
    await this.tabsKept(before, m.file, file, '移動');
    this.relocate(active, active, file);
  }

  // 一覧の行（名前で付けた枠）が、一覧の欄の中に全部見えているか。窓を低くすると、一覧の欄の下の端で行が数 px だけ見え、
  //   押すと下の仕切りに当たる。名前で付けた行の枠は、一覧の欄で切られないので、一覧の欄の見える枠と比べる
  async rowInList(row) {
    const b = (await this.app.bounds(row))?.bounds;
    if (!b) return false;
    const list = (await this.app.elements('memo-list')).find((e) => e.id === 'memo-list' && e.visible)?.visible;
    return !list || (b[1] >= list[1] - 1 && b[1] + b[3] <= list[1] + list[3] + 1);
  }

  // 一覧に見えているメモを 1 つ選び、右クリックのメニューから「メモを削除」か「開く」をする
  async contextMenu(kind, s) {
    const { app, model } = this;
    const shown = [];
    for (const t of Object.keys(model)) if (await this.rowInList(`row:memo:${model[t].file}`)) shown.push(t);
    if (shown.length === 0) return;
    const t = this.r.pick(shown);
    const m = model[t];
    const row = `row:memo:${m.file}`;
    if (kind === 'ctxOpen') {
      this.log(kind, `右クリック → 開く「${t}」`);
      await app.rightClick(row);
      await app.click('menu:開く');
      await app.waitFor((x) => x.doc?.file === m.file && x.doc.text === m.text, { message: `右クリックの「開く」で「${t}」が控えの本文で開かない` });
      return;
    }
    // 閲覧専用（lock）のメモ・メモが少ないときは消さない（パレットの削除と同じ）
    if (Object.keys(model).length <= 3 || (s.doc?.file === m.file && s.doc.locked)) return;
    this.log(kind, `右クリック → メモを削除「${t}」`);
    await this.waitListed(m.file);
    await app.rightClick(row);
    await app.click('menu:メモを削除');
    const x = await app.waitFor((x) => x.ask || !x.rows.includes(`memo:${m.file}`), { message: '削除の確認か、一覧から消える' });
    if (x.ask) await app.click(`ask:${x.ask.buttons[0]}`);
    await app.waitFor((x) => !x.ask && !x.memos.some((mm) => mm.file === m.file) && !x.tabs.some((tab) => tab.file === m.file) && !(x.other_tabs ?? []).includes(m.file), {
      message: `右クリックで消した「${t}」が、一覧かタブに残る`,
    });
    if (app.exists(m.rel)) fail(`右クリックで消した「${t}」のファイルが残っている`);
    delete model[t];
  }

  // 1 回の操作の間の、画面のスレッドの止まりの最大を覚え、上限を超えたら破れ（R116。lib.mjs の stall）
  noteStall(ms, detail = null) {
    const kind = this.kind;
    if (!kind || kind === 'restart') return; // 再起動は、起動して読み込む間を含むので見ない
    this.stalls[kind] = Math.max(this.stalls[kind] ?? 0, ms);
    if (ms > STALL_LIMIT_MS && KNOWN_STALL[kind]) return this.hitKnown(KNOWN_STALL[kind]);
    if (ms > STALL_LIMIT_MS) fail(`「${this.ops.at(-1)}」の間に、画面が ${ms.toFixed(0)}ms 止まった（上限 ${STALL_LIMIT_MS}ms）${stallSpans(detail)}`);
  }

  // 控えのメモの場所（と題）を変える。ファイルの本文と frontmatter は、変えた後のファイルから読む
  relocate(oldTitle, title, file) {
    const m = this.model[oldTitle];
    delete this.model[oldTitle];
    const rel = file.slice('vault/'.length);
    const text = this.app.file(rel);
    const fm = text.match(/^---\n([\s\S]*?)\n---\n/);
    this.model[title] = { ...m, rel, file, fm: fm ? fm[1] : null, disk: fm ? text.slice(fm[0].length) : text };
  }

  // 見えている物（再起動の前後で比べる）。tabs は操作中のペインのタブ（分割して空のペインを選んでいれば空）
  async visible() {
    const s = await this.app.state();
    const shown = new Set((await this.app.elements('')).filter((e) => e.visible).map((e) => e.id));
    return {
      サイドバー: shown.has('sidebar'),
      情報パネル: shown.has('side-panel'),
      分割: shown.has('pane-r'),
      タブ: s.tabs.map((t) => `${t.file}${t.pinned ? '（ピン）' : ''}`),
      もう一方のペインのタブ: s.other_tabs ?? null,
      操作中のペインが左: s.active_left ?? null,
      選択中のタブ: s.tabs.find((t) => t.active)?.file ?? null,
    };
  }

  // Ctrl+P・Ctrl+Shift+P・Ctrl+, が開き、Escape で閉じる（確認の画面が出ているときは見ない）
  async probe() {
    const { app } = this;
    for (const [key, opened] of ALWAYS_OPEN) {
      const s = await app.state();
      if (s.ask) return;
      await app.key(key);
      const ok = await app.waitFor(opened, { timeout: 1500 }).catch(() => null);
      if (!ok) {
        const x = await app.state();
        fail(`${key} を押しても開かない（focus ${x.focus}・modal ${x.modal}・settings ${!!x.settings}・quick ${JSON.stringify(x.quick)}）`);
      }
      await app.key('Escape');
      await app.waitFor((x) => x.quick === null && !x.settings, { message: `${key} で開いた物が Escape で閉じない` });
    }
  }

  // 開いているメモが一覧（vault）に載るのを待つ。新しいメモは保存してから一覧に載るまで 0.3〜0.4 秒あり、その間は
  // パレットに「このメモを削除」・ステータスなどが出ない（docs/parity-random.md の見つけた不具合。Electron 版は保存したときに一覧へ足す）
  async waitListed(file) {
    const s = await this.app.state();
    if (s.memos.some((m) => m.file === file)) return;
    this.hitKnown('保存した直後の新しいメモが、一覧に載るまでパレット・Ctrl+P に出ない');
    await this.app.waitFor((x) => x.memos.some((m) => m.file === file), { timeout: 5000, message: `「${file}」が一覧に載らない` });
  }

  // パレットから実行する。項目が無いとき（分割していないのに「分割を閉じる」など）は、パレットを閉じて、
  // optional なら何もしなかったことにし、そうでなければ失敗にする
  async command(label, { optional = false } = {}) {
    await this.app.command(label);
    const done = await this.app.waitFor((x) => x.quick === null, { timeout: 1500 }).catch(() => null);
    if (done) return true;
    await this.app.key('Escape');
    await this.app.waitFor((x) => x.quick === null, { message: 'パレットが Escape で閉じない' });
    if (!optional) fail(`パレットに「${label}」が無い`);
    this.ops[this.ops.length - 1] += '（項目が無かった）';
    return false;
  }

  // タブを運ぶ。両方のペインのタブから、別のタブ・もう一方のペイン・「+」・帯の空き・本文・ウィンドウの外へ動かし、
  //   離す・速く離す（途中の動きなし）・Esc・前面でなくなる、のどれかで終える
  async drag(s) {
    const { app, r } = this;
    const all = await app.elements('tab-');
    const shown = (re) => all.filter((e) => re.test(e.id) && e.visible && e.visible[2] > 4);
    const tabs = shown(/^tab-[lr]-\d+$/);
    if (!tabs.length) return;
    const from = r.pick(tabs);
    const mid = (e) => center({ x: e.visible[0], y: e.visible[1], w: e.visible[2], h: e.visible[3] });
    const [x, y] = mid(from);
    const main = await app.target('#main').catch(() => null);
    const places = [['外', -40, -40]];
    for (const t of tabs) places.push([`タブ ${t.id}`, ...mid(t)]);
    for (const b of shown(/^tab-new-\d$/)) {
      places.push([`「+」${b.id}`, ...mid(b)]);
      places.push([`帯の空き ${b.id}`, b.visible[0] + b.visible[2] + 40, b.visible[1] + b.visible[3] / 2]);
    }
    if (main) places.push(['本文', ...center(main)], ['本文の右', main.x + main.w - 30, main.y + main.h / 2]);
    const [where, tx, ty] = r.pick(places);
    const end = r.pick(['離す', '速く離す', 'Esc', '前面でなくなる', 'ウィンドウの外で離す']);
    this.log('drag', `タブ ${from.id} を${where}へ運んで${end}`);
    await app.mouse('move', x, y);
    await app.mouse('down', x, y);
    if (end !== '速く離す') await app.mouse('move', x + 8, y + 8);
    await app.mouse('move', tx, ty);
    if (end !== '速く離す') await app.send('frame');
    if (end === 'Esc') await app.key('Escape');
    if (end === '前面でなくなる') {
      // ほかの窓が前に出ると、マウスのつかみが外れ、離したことはこのウィンドウに届かない（離す出来事を送らない）
      await app.activate(false);
      await app.activate(true);
      for (let i = 0; i < 3; i++) await app.send('frame');
      const s = await app.state();
      const faint = await this.faintTabs();
      const layers = (await app.elements('drop-layer')).filter((e) => e.visible).length;
      // 運ぶ途中のまま戻らない不具合は R96 で直り、既知の扱いをやめた
      if (s.drag === true) fail('前面でなくなった後も、タブを運ぶ途中のまま（state.drag）');
      if (faint.length) fail(`前面でなくなった後も、タブが運ぶ途中の薄いまま: ${faint.join(', ')}`);
      if (layers) fail('前面でなくなった後も、本文の上の落とす先の層が出たまま');
      // GPUI はボタンを押したままの扱いなので、確かめた後に離しておく（次の操作のクリックを、運ぶ続きにしないため）
      await app.mouse('up', tx, ty);
      return;
    }
    const [ux, uy] = end === 'ウィンドウの外で離す' ? [-40, -40] : [tx, ty];
    await app.mouse('up', ux, uy);
  }

  // 字が薄いタブ（運んでいる間の薄さ 0x73 のまま）の id
  async faintTabs() {
    const out = [];
    for (const e of (await this.app.elements('tab-l-')).filter((e) => /^tab-l-\d+$/.test(e.id) && e.visible)) {
      const g = (await this.app.painted(`#${e.id}`)).glyphs.filter((x) => x.font);
      if (g.some((x) => parseInt(x.color.slice(7, 9), 16) < 0xc0)) out.push(e.id);
    }
    return out;
  }

  // 調べるとき（JADE_SOAK_UI_CHECK=1）だけ: ui-state.json のペインのタブの並びが、画面と同じになるのを待つ。
  // 再起動の前後でタブが食い違ったときに、どの操作から書く並びがずれたかを突き止めるため（ふだんは遅いので見ない）
  async checkUiState() {
    const { app } = this;
    const s = await app.state();
    const cur = s.tabs.map((t) => t.file);
    const other = s.other_tabs ?? [];
    const [left, right] = s.active_left === false ? [other, cur] : [cur, other];
    const same = () => {
      try {
        const ui = app.appFile('ui-state.json');
        return JSON.stringify(ui.tabs ?? []) === JSON.stringify(left) && JSON.stringify(ui.rightTabs ?? []) === JSON.stringify(right);
      } catch {
        return false;
      }
    };
    await waitUntil(same, { timeout: 3000 }).catch(() => {
      const ui = app.appFile('ui-state.json');
      fail(`ui-state.json のペインの並びが画面と違う\n  画面: 左 ${JSON.stringify(left)}・右 ${JSON.stringify(right)}\n  ui-state: 左 ${JSON.stringify(ui.tabs)}・右 ${JSON.stringify(ui.rightTabs)}`);
    });
  }

  // 毎回の操作のあとに見る約束
  async check() {
    const { app } = this;
    if (process.env.JADE_SOAK_UI_CHECK === '1') await this.checkUiState();
    const why = app.crashed();
    if (why) fail(why);
    const log = join(app.appData, 'jade-gpui', 'logs', 'errors.log');
    const lines = existsSync(log) ? readFileSync(log, 'utf8').split(/\r?\n/).filter(Boolean) : [];
    if (lines.length > this.errorsSeen) fail(`errors.log に書かれた: ${lines.slice(this.errorsSeen).join(' / ')}`);
    this.errorsSeen = lines.length;
    // 控えのメモのファイルが、控えの場所にある。Vault のメモのファイルの数が、控えの数と同じ（名前の変更・移動・削除の後に、
    //   古い場所へ作り直されない・同じメモのファイルが 2 つに分かれない。保存を裏へ出した後のレビュー。R162 の 3）
    for (const [t, m] of Object.entries(this.model)) if (!app.exists(m.rel)) fail(`「${t}」のファイル（${m.rel}）が無い`);
    const mdFiles = (dir, rel = '') =>
      readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
        e.isDirectory() ? mdFiles(join(dir, e.name), `${rel}${e.name}/`) : e.name.endsWith('.md') ? [`${rel}${e.name}`] : [],
      );
    const onDisk = mdFiles(app.vault).filter((f) => !/^仮\d+\//.test(f));
    const known = new Set(Object.values(this.model).map((m) => m.rel));
    const stray = onDisk.filter((f) => !known.has(f));
    if (stray.length) fail(`控えに無いメモのファイルがある（古い場所に作り直された・2 つに分かれた）: ${stray.join('・')}`);
    for (let i = 0; i < 2; i++) await app.send('frame');
    const s = await app.state();
    // 保存の列の約束（R162 の 3）: 列の仕事と、編集欄の書いている・止めている印は、いつまでも残らない。保存待ちは、書いている・
    //   止めている間だけ（頼んだのに列に無い・列にあるのに進まない・書き終えたのに印が落ちない、をその場で落とす）
    const q = s.queue;
    if (q) {
      if (q.running_ms != null && q.running_ms > 15000) fail(`保存の列の仕事が ${q.running_ms}ms たっても終わらない（${JSON.stringify(q)}）`);
      for (const e of q.editors) {
        if (e.busy_ms != null && e.busy_ms > 15000) fail(`「${e.file}」の保存の印（書いている ${e.writing}・止めている ${e.held}）が ${e.busy_ms}ms たっても落ちない（${JSON.stringify(q)}）`);
        if (e.again && !e.writing && !e.held) fail(`「${e.file}」の保存を頼んだのに、列に無い（保存待ちのまま、書いても止めてもいない）（${JSON.stringify(q)}）`);
      }
    }
    const shown = [s.notice, ...(s.notices ?? [])].filter((n) => n && ERROR_NOTICE.test(n));
    if (shown.length) fail(`エラーのお知らせが出た: ${shown.join(' / ')}`);
    // 何も押していないときに、残っていてはいけないもの
    if (s.drag === true) fail('何も押していないのに、運んでいる途中のまま（state.drag）');
    // 編集欄は、どちらか一方のペインのタブにだけある。ペインが出している本文は、そのペインのタブにある（2026-12-02 のユーザーの試しで、
    //   同じ無題が両方のペインのタブに入り、両方にカーソルが出た。app/panes.rs の activate_tab）
    if (s.panes) {
      const left = s.panes.tabs ?? [];
      const right = s.panes.other_tabs ?? [];
      const both = left.filter((id) => right.includes(id));
      if (both.length) fail(`同じ編集欄が両方のペインのタブにある（${both.join('・')}）`);
      if (new Set(left).size !== left.length || new Set(right).size !== right.length) fail('同じペインに、同じ編集欄のタブが 2 つある');
      if (s.panes.doc != null && !left.includes(s.panes.doc)) fail('操作中のペインが出している本文が、そのペインのタブに無い');
      if (s.panes.other_tabs && s.panes.other_doc != null && !right.includes(s.panes.other_doc)) fail('もう一方のペインが出している本文が、そのペインのタブに無い');
    }
    if (s.ask) fail(`確認の画面が開いたまま: ${JSON.stringify(s.ask)}`);
    if (s.quick !== null) fail(`パレット・Ctrl+P の欄が開いたまま: ${JSON.stringify(s.quick)}`);
    if (s.settings) fail('設定の画面が開いたまま');
    if (s.has_focus === false) fail(`ウィンドウの中のどこにもフォーカスが無い（focus ${s.focus}・modal ${s.modal}）`);
    // フォーカスは、いつも見えている物にある（見分けられる所だけ: 検索の欄・本文・パレット）
    // （R99 で見つけ、直った: サイドバーを隠したまま再起動すると、隠れた検索の欄にフォーカスが入った）
    if (s.focus === 'search' && !(await app.elements('search-field')).some((e) => e.id === 'search-field' && e.visible)) {
      fail('隠れた検索の欄にフォーカスがある（R99 の戻り）');
    }
    if (s.focus === 'editor' && !s.doc) fail('本文にフォーカスがあるのに、メモが開いていない');
    this.checkSecret(s);
    const layers = (await app.elements('drop-layer')).filter((e) => e.visible);
    if (layers.length) fail(`何も運んでいないのに、落とす先の層が出たまま（${layers.map((e) => e.id).join('・')}）`);
    // 状態と描いた物
    const actives = s.tabs.filter((t) => t.active).length;
    if (s.tabs.length && actives !== 1) fail(`選んでいるタブが ${actives} 個（${JSON.stringify(s.tabs)}）`);
    for (const e of (await app.elements('tab-')).filter((e) => /^tab-[lr]-\d+$/.test(e.id) && e.visible)) await this.checkTab(e);
    // タブの帯の約束（両方のペイン。重ならない・題と閉じるボタンが自分のタブの中・数が合う・字が重ならない。tabstrip.mjs）
    const strip = await tabStripProblems(app, s);
    if (strip.length) fail(`タブの帯の約束が破れた: ${strip.join(' / ')}`);
  }

  // 伏せる値（見本のメモ「引用」の「password: hunter2」の hunter2）は、カーソル・選択の無い行では、描いた字に 1 字も現れない
  // （状態の share.editor.lines。伏せ字は伏せた字のまま）。カーソルのある行では、編集のために見せてよい
  checkSecret(s) {
    if (!s.doc || !s.doc.text.includes(SECRET)) return;
    const lineOf = (pos) => s.doc.text.slice(0, pos).split('\n').length - 1;
    const [a, h] = s.doc.selection.map(lineOf);
    const [lo, hi] = [Math.min(a, h), Math.max(a, h)];
    // 打った字で「password:」の形が崩れた行は、伏せる対象でなくなるので見ない（元の形のままの行だけ）
    const docLines = s.doc.text.split('\n');
    const secretLine = (ix) => /^password: hunter2$/.test(docLines[ix] ?? '');
    const leaked = (s.share?.editor?.lines ?? []).filter((l) => (l.ix < lo || l.ix > hi) && secretLine(l.ix) && SECRET_PART.test(l.text));
    if (!leaked.length) return;
    // （記号を常に見せると伏せ字が外れる不具合は R102 で直り、既知の扱いをやめた。記号を常に見せる間も約束の破れにする）
    fail(`伏せる値が、カーソルの無い行に描かれている（${leaked.map((l) => `${l.ix} 行目 ${JSON.stringify(l.text)}`).join('・')}）`);
  }

  // タブ 1 つの字: 見える濃さ（運んでいる間の薄さ 0x73 のまま残っていない）・地と同じ色でない・タブの外にはみ出していない
  async checkTab(e) {
    const p = await this.app.painted(`#${e.id}`);
    const [bx, by, bw, bh] = e.bounds;
    // painted は枠に少しでも重なる字を返す（下の段の字の端も入る）ので、真ん中がタブの中にある字だけをタブの字とする
    const inside = (g) => {
      const [cx, cy] = [g.bounds[0] + g.bounds[2] / 2, g.bounds[1] + g.bounds[3] / 2];
      return cx >= bx && cx <= bx + bw && cy >= by && cy <= by + bh;
    };
    // マウスが乗ったままの所に出る吹き出しの字も、タブの上に重なって描かれるので除く
    const tips = (await this.app.elements('tooltip:')).filter((t) => t.visible).map((t) => t.visible);
    const onTip = (g) => {
      const [cx, cy] = [g.bounds[0] + g.bounds[2] / 2, g.bounds[1] + g.bounds[3] / 2];
      return tips.some(([x, y, w, h]) => cx >= x && cx <= x + w && cy >= y && cy <= y + h);
    };
    const glyphs = p.glyphs.filter((g) => g.font && g.visible && inside(g) && !onTip(g));
    for (const g of glyphs) {
      const alpha = parseInt(g.color.slice(7, 9), 16);
      if (alpha < 0xc0) fail(`タブ ${e.id} の字が薄いまま（${g.color}。運んでいる途中の見た目が残った？）`);
      const [gx, gy, gw, gh] = g.visible;
      if (gx < bx - 1 || gy < by - 1 || gx + gw > bx + bw + 1 || gy + gh > by + bh + 1) fail(`タブ ${e.id} の字がタブの外にはみ出している（字 ${JSON.stringify(g.visible)}・タブ ${JSON.stringify(e.bounds)}）`);
      // 字の下にある、いちばん上の不透明な地
      const [cx, cy] = [gx + gw / 2, gy + gh / 2];
      const under = p.quads
        .filter((q) => q.background && q.background.endsWith('ff') && q.order < g.order && q.visible && cx >= q.visible[0] && cx <= q.visible[0] + q.visible[2] && cy >= q.visible[1] && cy <= q.visible[1] + q.visible[3])
        .sort((a, b) => b.order - a.order)[0];
      if (under && contrast(under.background, g.color) < 1.5) fail(`タブ ${e.id} の字（${g.color}）が地（${under.background}）とほとんど同じ色`);
    }
  }

  // メモリ（Private Bytes。MB）を測り、増え続けていれば失敗にする（最初の値は起動直後で低いので、2 回目から比べる）
  sampleMemory(limitMb) {
    const { priv } = processMemory(this.app.proc.pid);
    this.heap.push(priv);
    if (this.heap.length >= 3 && priv - this.heap[1] > limitMb) fail(`メモリが増え続けている（${this.heap.join(' → ')} MB）`);
  }

  // 描いた画面を PNG にして、一時フォルダに残す（失敗したときに目で見るため。Electron 版の soak-failure.png）。残した場所を返す
  async screenshot() {
    try {
      const [w, h] = (await this.app.state()).viewport;
      const p = await this.app.pixels({ x: 0, y: 0, w, h });
      const file = join(this.app.dir, 'soak-failure.png');
      writeFileSync(file, encodeRgbaPng(p.w, p.h, p.data));
      return file;
    } catch (e) {
      return `（画面を残せません: ${e.message}）`;
    }
  }

  // 画面の状態の要点（失敗したときに添える）
  async snapshot() {
    try {
      const s = await this.app.state();
      return JSON.stringify({ doc: s.doc && { file: s.doc.file, dirty: s.doc.dirty, locked: s.doc.locked }, tabs: s.tabs, focus: s.focus, modal: s.modal, notice: s.notice, ask: s.ask, quick: s.quick, drag: s.drag }, null, 1);
    } catch (e) {
      return `（画面の状態を読めません: ${e.message}）`;
    }
  }
}

// app を起動し、until() が偽になるまで（か steps 回）操作する。破れたら { message, seed, ops, state, dir }、破れなければ null
// 無作為の操作の最初の状態（見本のメモ）でアプリを起動する
// env は足す環境変数（遅いディスクの JADE_E2E_SLOW_DISK_MS など。R162）
export function launchSoakApp(env = {}) {
  const files = Object.fromEntries(Object.entries(MEMOS).map(([k, v]) => [`${k}.md`, v]));
  return App.launch({ files, prefs: { windowGlass: false }, uiState: { tabs: START_TABS }, env: { JADE_E2E_SLOW_TRASH_MS: String(SLOW_TRASH_MS), JADE_E2E_SLOW_HISTORY_MS: String(SLOW_HISTORY_MS), ...env } });
}

// app（無ければ launchSoakApp で起動する）を、until() が偽になるまで（か steps 回）操作する。
//   メモリは memoryEvery 回ごとに測り、3 回目から比べる（2 回目より memoryLimitMb 増えたら破れ）。
//   なので、memoryEvery × 3 回より短い回し（関門 ② の 80 回など）では、メモリは見ていない
export async function runSoak({ app = null, seed, ops = OPS, steps = Infinity, until = () => true, memoryEvery = 40, memoryLimitMb = 300, onProgress = () => {}, keepOnFailure = false }) {
  app ??= await launchSoakApp();
  const soak = new Soak(app, seed, ops);
  try {
    while (soak.ops.length < steps && until()) {
      soak.kind = null;
      await app.stall();
      await soak.step();
      // 乗せる手（リンクに乗せる・Ctrl を押して乗せる）は、並びの種とは別の種で、操作の後に挟む（操作の種類と順は変わらないが、
      //   挟んだ手と見本の本文に足した行のため、2026-12-02 より前に見つけた種の「何回目」は再現しない。docs/parity-random.md）
      await soak.maybeHover();
      // 止まりの最大と、その間に画面のスレッドでしていた仕事の区間（R162。e2e/mod.rs の stall の detail）
      const st = await app.send('stall', { reset: true, detail: true });
      soak.noteStall(st.ms, st);
      await soak.check();
      if (soak.ops.length % memoryEvery === 0) soak.sampleMemory(memoryLimitMb);
      onProgress(soak);
    }
    await app.close();
    return { ok: true, soak };
  } catch (e) {
    const state = await soak.snapshot();
    const shot = keepOnFailure ? await soak.screenshot() : null;
    // 全部の操作も残す（直前の 25 操作より前に原因があるとき、調べるため）
    if (keepOnFailure) writeFileSync(join(app.dir, 'soak-ops.txt'), soak.ops.map((o, i) => `${i + 1}. ${o}`).join('\n'));
    if (keepOnFailure) process.env.JADE_E2E_KEEP = '1';
    await app.kill().catch(() => {});
    // 約束の破れでない例外（命令の返事が無い・待ちの時間切れ）は、どこで起きたかを見るため stack も出す
    return { ok: false, soak, message: e instanceof Broken ? e.message : `${e.message}\n${e.stack}`, state, shot, dir: app.dir };
  }
}

// 止まりの間に画面のスレッドでしていた仕事（区間の名前・長さ。入れ子は字下げ）と、区間に入っていない時間（GPUI の組み立て・描くなど）
export function stallSpans(detail) {
  if (!detail?.spans) return '';
  const lines = detail.spans.map(([name, depth, at, ms]) => `${'  '.repeat(depth + 1)}${name} ${ms}ms（${at}ms から）`);
  return [
    '',
    '  止まりの間の画面のスレッドの仕事:',
    ...(lines.length ? lines : ['  （区間の記録なし）']),
    `  区間に入っていない時間: ${detail.other_ms}ms`,
  ].join('\n');
}

// 操作の種類ごとの、画面のスレッドの止まりの最大（長い順）
export function stallSummary(soak) {
  return Object.entries(soak.stalls)
    .sort((a, b) => b[1] - a[1])
    .map(([k, ms]) => `${k} ${ms.toFixed(0)}`)
    .join('・');
}

// 失敗の知らせ（種と直前の操作）
export function soakReport(res, rerun) {
  const { soak } = res;
  return [
    `約束が破れました: ${res.message}`,
    `種 ${soak.seed}（${rerun} で同じ並びをやり直せる）`,
    `${soak.ops.length} 回目の操作のあと。直前の操作:`,
    ...soak.ops.slice(-25).map((o, i) => `  ${soak.ops.length - Math.min(25, soak.ops.length) + i + 1}. ${o}`),
    `画面の状態: ${res.state}`,
  ].join('\n');
}

// run.mjs の app から呼ぶ（決めた時間だけ回す）
export async function soak(opt) {
  console.log(`アプリ全体の無作為の操作: ${opt.minutes} 分、種 ${opt.seed}`);
  const end = Date.now() + opt.minutes * 60000;
  const res = await runSoak({
    seed: opt.seed,
    until: () => Date.now() < end,
    keepOnFailure: true,
    onProgress: (s) => s.ops.length % 200 === 0 && console.log(`  ${s.ops.length} 回（残り ${Math.max(0, Math.round((end - Date.now()) / 60000))} 分）`),
  });
  const counts = Object.entries(res.soak.counts).map(([k, n]) => `${k} ${n}`).join('・');
  console.log(`止まりの最大（ms）: ${stallSummary(res.soak)}`);
  const known = Object.entries(res.soak.known);
  if (known.length) console.log(`当たった既知の不具合: ${known.map(([k, n]) => `${k}（${n} 回）`).join('・')}`);
  if (res.ok) {
    const h = res.soak.heap;
    console.log(`約束は破れませんでした（${res.soak.ops.length} 回の操作。メモリ ${h.length ? `最初 ${h[0]}・最大 ${Math.max(...h)}・最後 ${h.at(-1)}` : '-'} MB）`);
    console.log(`内訳: ${counts}`);
    return 0;
  }
  console.error(soakReport(res, `node tools/e2e/random/run.mjs app --seed ${opt.seed} --minutes ${opt.minutes}`));
  console.error(`内訳: ${counts}`);
  console.error(`テスト用のデータを残しました: ${res.dir}（描いた画面: ${res.shot}）`);
  return 1;
}
