// 実データの点検（Electron 版の test/realdata/run.js の書き起こし）: 渡したフォルダの複製を、release 版の jade-gpui
//   （ウィンドウを出さない E2E の起動。tools/e2e/lib.mjs）で全部開き、アプリの操作で書き直しても、何も壊れないことを確かめる。
//   テスト用に作った文書には無い、実際の書き方（frontmatter の書き方・文字コード・改行・BOM・記法の組み合わせ）で起きる不具合を拾う。
//
//   メモごとに確かめること（どれかに当てはまれば失敗）:
//     1. 開く: 編集欄の本文が、ファイルの本文（BOM を除き、改行を LF にそろえ、frontmatter を除いたもの）と同じ
//     2. 保存し直す（Ctrl+S。アプリの保存の処理そのもの）: ファイルが 1 バイトも変わらない
//     3. ステータスを付けて戻す（コマンドパレット。frontmatter を書く道）: 戻した後、ファイルが 1 バイトも変わらない
//     4. タグを付けて外す（「+ タグ」と札の ×。frontmatter の tags を書く道）: 外した後、ファイルが 1 バイトも変わらない
//     5. 名前を変えて戻す（題の欄。リンクを書き換える確認には「書き換える」）: 戻した後、どのファイルも 1 バイトも変わらない
//     どの段でも: アプリが落ちない、エラーの記録（APPDATA の logs\errors.log）が増えない、失敗のお知らせが出ない
//   メモ以外のファイル（画像・SVG）: 全部を 2 周開き、落ちない・エラーが出ない・2 周目でメモリが増え続けない
//   最後に、全部のファイルを複製した直後と比べる（増えた・無くなった・変わったファイルが無い）
//
//   元のフォルダには書き込まない（一時フォルダ %TEMP%\jade-e2e-* に複製して使い、終わったら消す。lib.mjs の App.launch）。
//   Ctrl+C などで止めても消す。それでも残った写し（印のファイル jade-realdata.pid がある物）は、次に回したときに消す。
//   終わった後に %TEMP%\jade-e2e-* を見て、写しが残っていないことを確かめる。
//   中身はこの PC の中でだけ扱い、どこにも送らない。画面には、既定では問題の種類ごとの件数だけを出し、パスとメモの中身
//   （題・食い違った位置の前後の数文字）は伏せる（結果を報告やログに貼っても、中身が出ないように）。
//
//   実行: node tools/realdata/run.mjs <フォルダ> [--quick] [--limit N] [--show-paths]
//     フォルダ: 引数、環境変数 JADE_REAL_VAULT の順に探す。どちらも無ければ、飛ばしたことを知らせて終わる（終了コード 0）
//     --quick: 開く・保存し直すだけにする（3〜5 を飛ばす。Electron 版の点検と同じ範囲）
//     --limit N: 先頭から N 件のメモだけを点検する（道具を直すとき）
//     --show-paths: 問題のあったメモのパスと、食い違った位置の前後の数文字を出す（自分の PC の画面で原因を調べるとき）
//   見本のフォルダは tools/realdata/samples.mjs で作る（実 Vault の代わりに、いろいろな書き方を集めたもの）
import { cpSync, existsSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { createHash } from 'node:crypto';
import { basename, join, posix, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { App, processMemory, waitUntil } from '../e2e/lib.mjs';

// 複製しないフォルダ（Jade も読まない・大きい。Electron 版と同じ）
const SKIP_DIRS = new Set(['.git', '.obsidian', '.trash', 'node_modules']);
// これより開くのが遅いメモを知らせる（失敗にはしない。速さの判定は tools/perf の役目）
const SLOW_MS = 500;
// ツリーに出して開く、メモ以外のファイルの拡張子（アプリがタブで開く画像。image_store.rs の is_image_path）
const IMAGE_EXTS = 'svg png jpg jpeg gif webp bmp ico';
// 付けて外すタグの名前（元のメモに無い名前）
const PROBE_TAG = 'jade点検タグ';
// 名前を変えるときに足す文字
const RENAME_SUFFIX = '_点検';
// 2 周目の画像を開いた後のメモリが、1 周目の後よりこれ以上増えたら「増え続ける」とする（MB。開くたびに少し揺れるので幅を持つ）
const MEMORY_GROWTH_MB = 64;
// 失敗とみなすお知らせ（アプリの失敗の文の言い回し。errlog に残らない失敗もお知らせには出る）
const FAILURE_NOTICE = /できません|できませんでした|失敗|エラー|読めない|食い違/;
// ステータスの名前（画面の札・コマンドの名前）→ frontmatter に書く値（jade-core の status.rs の label と key）
const STATUS_KEYS = { 進行中: 'active', 保留: 'on-hold', 完了: 'done', 中止: 'dropped' };

function argValue(name) {
  const i = process.argv.indexOf(name);
  return i >= 0 ? process.argv[i + 1] : undefined;
}

function sourceDir() {
  const pos = process.argv.slice(2).find((a, i, all) => !a.startsWith('--') && all[i - 1] !== '--limit');
  return pos ?? process.env.JADE_REAL_VAULT ?? null;
}

const sha1 = (buf) => createHash('sha1').update(buf).digest('hex');

// フォルダの中のファイルを、相対パス → { ハッシュ, 更新日時 } にする（比べるため。中身そのものは持たない）
function snapshot(dir) {
  const out = new Map();
  const walk = (d, rel) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const full = join(d, e.name);
      if (e.isDirectory()) {
        if (!SKIP_DIRS.has(e.name)) walk(full, posix.join(rel, e.name));
      } else if (e.isFile()) {
        out.set(posix.join(rel, e.name), { hash: sha1(readFileSync(full)), mtime: statSync(full).mtimeMs });
      }
    }
  };
  walk(dir, '');
  return out;
}

// ---------- ファイルの読み書きの規則（Electron 版と同じ。jade-rs もこの規則で書くことを確かめる） ----------
const BOM = String.fromCharCode(0xfeff);

// ファイルを、BOM・改行の形・LF にそろえた文字・frontmatter の元の文字（raw。無ければ null）・本文に分ける。
//   Electron 版の main/textfile.js の decodeText（改行は CRLF と LF の多い方。単独の CR は数えない）と、main/vault.js の parseFile
export function splitFile(bytes) {
  let text = bytes.toString('utf8');
  const bom = text.startsWith(BOM);
  if (bom) text = text.slice(1);
  const crlf = (text.match(/\r\n/g) || []).length;
  const lf = (text.match(/\n/g) || []).length - crlf;
  const norm = text.replace(/\r\n?/g, '\n');
  const m = norm.match(/^---\n([\s\S]*?)\n---\n?/);
  return { bom, crlf: crlf > lf, norm, raw: m ? m[1] : null, body: m ? norm.slice(m[0].length) : norm };
}

// 画面で扱う本文（BOM を除き、改行を LF にそろえ、frontmatter を除いたもの）
export const bodyOf = (bytes) => splitFile(bytes).body;

// frontmatter の中の status の値（無ければ null）
export function statusLine(bytes) {
  return splitFile(bytes).raw?.match(/^status:\s*(.*)$/m)?.[1]?.trim() ?? null;
}

// frontmatter の raw の status の行を書き換える（key が null なら外す）。Electron 版の renderer/status.js の withMetaStatus
export function withStatusRaw(raw, key) {
  const line = key ? `status: ${key}` : null;
  if (raw === null) return line;
  const out = [];
  let replaced = false;
  for (const l of raw.split('\n')) {
    if (/^status:/.test(l)) {
      if (!replaced && line) out.push(line);
      replaced = true;
      continue;
    }
    out.push(l);
  }
  if (!replaced && line) out.push(line);
  const text = out.join('\n');
  // 項目が無くなったら、frontmatter ごと消す
  return text.trim() ? text : null;
}

// frontmatter の raw の tags（tag）の行と、その下の箇条書きを、`tags: [a, b]` の 1 行にする。Electron 版の renderer/tags.js の withMetaTags
export function withTagsRaw(raw, tags) {
  const line = tags.length ? `tags: [${tags.join(', ')}]` : null;
  if (raw === null) return line;
  const out = [];
  let replaced = false;
  let inList = false;
  for (const l of raw.split('\n')) {
    if (inList && /^\s+-/.test(l)) continue;
    inList = false;
    if (/^tags?:/.test(l)) {
      if (!replaced && line) out.push(line);
      replaced = true;
      inList = true;
      continue;
    }
    out.push(l);
  }
  if (!replaced && line) out.push(line);
  const text = out.join('\n');
  return text.trim() ? text : null;
}

// raw と本文から、ファイルに書く中身を作る。Electron 版の main/vault.js の buildFile と main/textfile.js の encodeText。
//   ただし、組み立てた文字が今の文字（LF にそろえた物）と同じなら、書かない（jade-core の save.rs・Electron 版の saveMemo）
export function written(bytes, raw) {
  const f = splitFile(bytes);
  const text = (raw !== null ? `---\n${raw}\n---\n` : '') + f.body;
  if (text === f.norm) return bytes;
  return Buffer.from((f.bom ? BOM : '') + (f.crlf ? text.replace(/\r?\n/g, '\r\n') : text), 'utf8');
}

// 2 つの文字列の、最初に食い違う位置と、その前後の数文字（中身を長く出さない）
export function firstDiff(a, b, labels = ['ファイル', '編集欄']) {
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  const around = (s) => JSON.stringify(s.slice(Math.max(0, i - 8), i + 12));
  return `${i} 文字目（${labels[0]}: ${around(a)} / ${labels[1]}: ${around(b)}）`;
}

// 2 つのバイト列の、最初に食い違う位置と、その前後の数バイト（\xNN の形。中身を長く出さない）
export function firstByteDiff(a, b) {
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  const around = (buf) => JSON.stringify(buf.subarray(Math.max(0, i - 8), i + 12).toString('latin1'));
  return `${i} バイト目（前: ${around(a)}・${a.length} バイト / 後: ${around(b)}・${b.length} バイト）`;
}

// 画面に出す物を決める。既定では、パスとメモの中身（題・本文の前後の文字）を伏せて、問題の種類ごとの件数だけを出す
//   （実 Vault の写しで回した結果を、報告やログに貼っても中身が出ないように）。--show-paths のときだけ、パスと前後の文字を出す
let SHOW_PATHS = false;

class Checker {
  constructor(app, before) {
    this.app = app;
    this.before = before; // 相対パス → { hash, mtime }（複製した直後）
    this.original = new Map(); // 相対パス → 中身（点検したメモの、複製した直後の中身。食い違いの位置を出すため）
    // 問題（{ kind: 中身を含まない種類, text: パスと前後の文字を含む詳しい文 }）
    this.problems = [];
    // Electron 版と同じ規則で書き直したファイル（問題ではない。元のバイトとは違う）
    this.rewrites = [];
    this.logLines = 0;
    this.notices = 0;
  }

  rel(file) {
    return file.replace(/^vault\//, '');
  }

  bytes(rel) {
    return readFileSync(join(this.app.vault, rel));
  }

  // kind は中身を含まない種類（段の名前と、起きたこと）。text はパスや前後の文字を含む詳しい文（--show-paths のときだけ出す）
  problem(kind, text) {
    this.problems.push({ kind, text });
    console.log(`  NG ${SHOW_PATHS ? text : kind}`);
  }

  // 前に確かめた後に出た、エラーの記録と失敗のお知らせ（どれも、その段の問題として残す）
  async drainErrors(rel, step) {
    const where = rel ? `${rel}（${step}）` : step;
    const log = join(this.app.appData, 'jade-gpui', 'logs', 'errors.log');
    if (existsSync(log)) {
      const lines = readFileSync(log, 'utf8').split(/\r?\n/).filter(Boolean);
      for (const l of lines.slice(this.logLines)) {
        let kind = '?';
        let message = l;
        try {
          const v = JSON.parse(l);
          kind = v.kind;
          message = v.message;
        } catch {
          // 前の形の行は、そのまま出す
        }
        this.problem(`${step}: エラーの記録（${kind}）`, `${where}: エラーの記録（${kind}）: ${String(message).slice(0, 160)}`);
      }
      this.logLines = lines.length;
    }
    const s = await this.app.state();
    for (const n of s.notices.slice(this.notices)) {
      if (FAILURE_NOTICE.test(n)) this.problem(`${step}: 失敗のお知らせ`, `${where}: 失敗のお知らせ: ${n.slice(0, 160)}`);
    }
    this.notices = s.notices.length;
    return s;
  }

  // 前の段の後から変わったファイルを、問題として残す。step は段の名前、rel はその段で扱ったメモ（無ければ null）。
  //   expect: { 相対パス: 中身 }。アプリが Electron 版と同じ規則で書き直すはずのファイル（ステータス・タグの往復で frontmatter の
  //   書き方を `tags: [a, b]` にそろえる、など）。その中身と同じなら、問題にせず「Electron 版と同じ書き直し」として残す
  checkUnchanged(rel, step, expect = {}) {
    const where = rel ? `${rel}（${step}）` : step;
    const now = snapshot(this.app.vault);
    for (const [file, b] of this.before) {
      const n = now.get(file);
      const want = expect[file];
      if (!n) {
        this.problem(`${step}: ファイルが無くなった`, `${where}: ${file} が無くなりました`);
        this.before.delete(file);
      } else if (want && n.hash === sha1(want)) {
        if (n.hash !== b.hash) this.rewrites.push({ kind: step, text: `${where}: ${file}（${firstByteDiff(this.original.get(file) ?? want, want)}）` });
        this.before.set(file, n);
      } else if (n.hash !== b.hash || want) {
        const was = want ?? this.original.get(file);
        const detail = was ? `: ${firstByteDiff(was, this.bytes(file))}` : '';
        const what = want ? 'Electron 版の規則で書いた物と違う' : '中身が変わった';
        this.problem(`${step}: ${what}`, `${where}: ${file} の中身が${want ? '、Electron 版の規則で書いた物と違います' : '変わりました'}${detail}`);
        // 次の段で同じ食い違いを数え直さないよう、今の中身を基準にする
        this.before.set(file, n);
      }
    }
    for (const file of now.keys()) {
      if (!this.before.has(file)) {
        this.problem(`${step}: ファイルが増えた`, `${where}: ${file} が増えました`);
        this.before.set(file, now.get(file));
      }
    }
  }

  // タイトルの下のステータスの札が want（null なら無し）になるまで待つ。待っても変わらなければ問題にする
  async waitChip(want, rel, step) {
    try {
      await this.app.waitFor((s) => (s.status?.chip?.replace(/!$/, '') ?? null) === want, { timeout: 5000, message: '' });
      return true;
    } catch {
      this.problem(`${step}: ステータスの札が変わらない`, `${rel}（${step}）: ステータスの札が「${want ?? '無し'}」になりません`);
      return false;
    }
  }

  // 前の段が残した画面（パレット・確認の画面）を閉じる。次の段のキーが、残った画面に入らないように
  async clearOverlays(rel, step) {
    for (let i = 0; i < 3; i++) {
      const s = await this.app.state();
      if (s.quick === null && !s.ask && s.status?.tag_input == null) return;
      await this.app.key('Escape');
    }
    this.problem(`${step}: 開いた画面が閉じない`, `${rel}（${step}）: 開いた画面（パレット・確認・タグの入力欄）が閉じません`);
  }

  // ファイルが prev と違う中身になるまで待つ（アプリが書いた）。待っても変わらなければ問題にする
  async waitWritten(rel, prev, step) {
    try {
      await waitUntil(() => !this.bytes(rel).equals(prev), { timeout: 5000, message: '' });
      return true;
    } catch {
      this.problem(`${step}: ファイルが書き換わらない`, `${rel}（${step}）: ファイルが書き換わりません`);
      return false;
    }
  }
}

// 1. 開く。編集欄の本文がファイルの本文と同じか。戻り値: 開いた状態（開けなければ null）と時間
async function open(c, file) {
  const t0 = performance.now();
  try {
    await c.app.area('core', 'open', { file });
    const s = await c.app.waitFor((s) => s.doc?.file === file, { timeout: 15000, message: '' });
    return { s, ms: performance.now() - t0 };
  } catch (e) {
    c.problem('開く: 開けない', `${file}: 開けません: ${e.message.split('\n')[0]}`);
    return { s: null, ms: performance.now() - t0 };
  }
}

// 2. Ctrl+S で保存し直す（本文にフォーカスを置いてから。アプリの保存の処理そのもの）
async function resave(c, rel) {
  const before = c.bytes(rel);
  await c.app.select(0);
  await c.app.key('Ctrl+S');
  await c.drainErrors(rel, '保存し直す');
  // 組み立て直した文字が読んだ文字と同じなら書かない。違う（frontmatter の閉じの後に改行が無いなど）なら、Electron 版と同じく組み立てた物を書く
  c.checkUnchanged(rel, '保存し直す', { [rel]: written(before, splitFile(before).raw) });
}

// 3. ステータスを付けて戻す（コマンドパレット）。元のステータスが読めない値なら飛ばす（付けると元の値を失う）
async function roundTripStatus(c, rel, s) {
  const raw = statusLine(c.bytes(rel));
  const chip = s.status?.chip?.replace(/!$/, '') ?? null;
  if (raw !== null && !chip) return 'ステータスが知らない値なので飛ばした';
  const to = chip === '進行中' ? '保留' : '進行中';
  const prev = c.bytes(rel);
  // Electron 版の規則で、付けてから戻した後の中身（2 回書く。戻すときは、付けた後の中身から組み立てる）
  const midWant = written(prev, withStatusRaw(splitFile(prev).raw, STATUS_KEYS[to]));
  // 戻すときは、札の名前の値で書く（元が "Done" のように書いてあっても、書き戻すのは done。Electron 版と同じ）
  const want = written(midWant, withStatusRaw(splitFile(midWant).raw, chip ? STATUS_KEYS[chip] : null));
  await c.app.command(`このメモのステータス: ${to}`);
  if (!(await c.waitWritten(rel, prev, 'ステータスを付ける'))) return null;
  // パレットの候補（「外す」など）は、一覧が書いたファイルを読み直してから変わるので、札が変わるのを待ってから戻す
  if (!(await c.waitChip(to, rel, 'ステータスを付ける'))) return null;
  const mid = c.bytes(rel);
  await c.app.command(chip ? `このメモのステータス: ${chip}` : 'このメモのステータスを外す');
  await c.waitWritten(rel, mid, 'ステータスを戻す');
  await c.waitChip(chip, rel, 'ステータスを戻す');
  await c.drainErrors(rel, 'ステータスを付けて戻す');
  c.checkUnchanged(rel, 'ステータスを付けて戻す', { [rel]: want });
  return null;
}

// 4. タグを付けて外す（「+ タグ」と、付けたタグの札の ×）
async function roundTripTag(c, rel, tags) {
  const xs = new Set((await c.app.elements('tag-x')).map((e) => e.id));
  const prev = c.bytes(rel);
  // Electron 版の規則で、付けてから外した後の中身（tags の行は `tags: [a, b]` の 1 行にそろう）
  const midWant = written(prev, withTagsRaw(splitFile(prev).raw, [...tags, PROBE_TAG]));
  const want = written(midWant, withTagsRaw(splitFile(midWant).raw, tags));
  try {
    await c.app.click('#tag-add');
    await c.app.waitFor((s) => s.status.tag_input !== null, { message: '' });
  } catch {
    c.problem('タグを付ける: 入力欄が出ない', `${rel}: タグの入力欄が出ません`);
    return;
  }
  await c.app.type(PROBE_TAG);
  await c.app.key('Enter');
  if (!(await c.waitWritten(rel, prev, 'タグを付ける'))) return;
  // 付けたタグの × は、付ける前に無かったもの
  let added;
  try {
    added = await waitUntil(async () => (await c.app.elements('tag-x')).find((e) => !xs.has(e.id)), { message: '' });
  } catch {
    c.problem('タグを外す: 付けたタグの × が出ない', `${rel}: 付けたタグの × が出ません`);
    return;
  }
  const mid = c.bytes(rel);
  await c.app.click(`#${added.id}`);
  await c.waitWritten(rel, mid, 'タグを外す');
  await c.drainErrors(rel, 'タグを付けて外す');
  c.checkUnchanged(rel, 'タグを付けて外す', { [rel]: want });
}

// 題の欄で名前を変え、保存する（リンクを書き換えるかの確認には「書き換える」）。戻り値: 新しい仮想パス。
//   変えられなければ { kind, text } を投げる（kind は中身を含まない種類。Checker.problem）
async function renameTo(c, file, title) {
  const fail = (kind, text) => Object.assign(new Error(text), { kind: `名前を変えて戻す: ${kind}`, text });
  await c.clearOverlays(file, '名前を変える前');
  await c.app.click('title');
  await c.app.key('Ctrl+A');
  await c.app.type(title);
  // 題の欄に入らなかったまま Ctrl+S を押すと、本文に打った文字を保存してしまうので、確かめてから押す
  if ((await c.app.state()).doc?.title !== title) {
    await c.app.key('Escape');
    throw fail('題の欄に打てない', `${file}: 題の欄に「${title}」を打てません`);
  }
  await c.app.key('Ctrl+S');
  const want = `${posix.dirname(file)}/${title}.md`;
  // 待っても変わらなければ、そのときの様子（開いているメモ・確認の画面・お知らせ）を添える
  const wait = async (pred) => {
    try {
      return await c.app.waitFor(pred, { timeout: 10000, message: '' });
    } catch {
      const s = await c.app.state();
      const active = s.tabs.findIndex((t) => t.active);
      throw fail(
        '名前が変わらない',
        `${file}: 名前が「${title}」になりません（開いている: ${s.doc?.file}・フォーカス: ${s.focus}・確認: ${s.ask?.message?.slice(0, 60) ?? '無し'}・` +
          `タブ ${s.tabs.length} 個の ${active + 1} 番目（最後の 3 つ: ${s.tabs.slice(-3).map((t) => t.file).join('・')}）・` +
          `直前のお知らせ: ${s.notices.slice(-3).map((n) => n.slice(0, 50)).join(' / ')}）`,
      );
    }
  };
  const s = await wait((s) => s.ask || s.doc?.file === want);
  if (s.ask) {
    if (!s.ask.buttons.includes('リンクを書き換える')) throw fail('思っていない確認が出た', `${file}: 名前を変えると、思っていない確認が出ました: ${s.ask.message.slice(0, 80)}`);
    await c.app.answer('リンクを書き換える');
    await wait((s) => s.doc?.file === want && !s.ask);
  }
  return want;
}

// 5. 名前を変えて戻す
async function roundTripRename(c, file, title) {
  try {
    const renamed = await renameTo(c, file, `${title}${RENAME_SUFFIX}`);
    await renameTo(c, renamed, title);
  } catch (e) {
    if (!e.kind) throw e;
    c.problem(e.kind, e.text);
  }
  await c.drainErrors(c.rel(file), '名前を変えて戻す');
  c.checkUnchanged(c.rel(file), '名前を変えて戻す');
}

async function checkMemo(c, m, quick) {
  const rel = c.rel(m.file);
  c.original.set(rel, c.bytes(rel));
  const { s, ms } = await open(c, m.file);
  if (!s) return { ms };
  await c.clearOverlays(rel, '開く');
  const want = bodyOf(c.bytes(rel));
  if (s.doc.text !== want) c.problem('開く: 編集欄の本文がファイルの本文と違う', `${rel}: 開いたときに、編集欄の本文がファイルの本文と違います（${firstDiff(want, s.doc.text)}）`);
  const opened = await c.drainErrors(rel, '開く');
  await resave(c, rel);
  if (quick) return { ms };
  if (opened.doc.locked) return { ms, skipped: '閲覧専用なので、ステータス・タグ・名前を飛ばした' };
  const notes = [];
  // ステータス・タグの欄は、frontmatter が読めない（書き換えられない）メモでは出ない（tag_field.rs）
  const st = await c.app.state();
  if (st.status?.row) {
    const why = await roundTripStatus(c, rel, st);
    if (why) notes.push(why);
    await c.clearOverlays(rel, 'ステータスの後');
    if ((await c.app.state()).status?.row?.includes('+ タグ')) {
      // タイトルの下に並ぶ、frontmatter のタグ（#名前）
      const tags = (await c.app.state()).status.row.filter((t) => t.startsWith('#')).map((t) => t.slice(1));
      await roundTripTag(c, rel, tags);
      await c.clearOverlays(rel, 'タグの後');
    } else notes.push('「+ タグ」が無いので、タグを飛ばした');
  } else notes.push('ステータス・タグの欄が無いので飛ばした');
  await roundTripRename(c, m.file, m.title);
  return { ms, skipped: notes.join('・') || null };
}

// メモ以外のファイル（画像・SVG）を 2 周開き、2 周目でメモリが増え続けないか
async function checkFiles(c, files, skipped) {
  if (!files.length) return;
  const pid = c.app.proc.pid;
  const rounds = [];
  for (let round = 1; round <= 2; round++) {
    for (const file of files) {
      try {
        await c.app.area('core', 'open', { file });
        await c.app.waitFor((s) => s.tabs.some((t) => t.active && t.file === file), { timeout: 15000, message: '' });
      } catch (e) {
        // images フォルダ（貼った画像の置き場）は、Electron 版と同じく一覧に出さないので、一覧の行からは開けない（scan.rs の IMAGE_DIR）
        if (/がありません/.test(e.message)) {
          if (round === 1) skipped.push({ kind: '一覧に出ない（images フォルダ）ので、開かなかった画像', text: c.rel(file) });
        } else c.problem('画像・SVG を開く: 開けない', `${c.rel(file)}: 開けません: ${e.message.split('\n')[0]}`);
      }
      await c.drainErrors(c.rel(file), '画像・SVG を開く');
      if (c.app.crashed()) throw new SafeError(`画像・SVG を開いたら落ちました${SHOW_PATHS ? `（${c.rel(file)}）` : ''}: ${crashSummary(c.app.crashed(), SHOW_PATHS)}`);
    }
    // 開いた画像を描き終えて、捨てる物を捨てるまで少し待ってから測る
    await new Promise((r) => setTimeout(r, 1500));
    rounds.push(processMemory(pid));
  }
  const [a, b] = rounds;
  console.log(`  画像・SVG ${files.length} 件を 2 周開いた後のメモリ（Private Bytes）: 1 周目 ${a.priv}MB・2 周目 ${b.priv}MB`);
  if (b.priv - a.priv > MEMORY_GROWTH_MB) {
    const text = `画像・SVG を開き直すたびにメモリが増えます（1 周目 ${a.priv}MB → 2 周目 ${b.priv}MB）`;
    c.problem(text, text);
  }
  c.checkUnchanged(null, '画像・SVG を開く');
}

// 並び（{ kind, text }）を、--show-paths なら詳しい文で、無ければ種類ごとの件数で出す
function listOut(items) {
  if (SHOW_PATHS) return items.map((t) => `    ${t.text}`).join('\n');
  const count = new Map();
  for (const t of items) count.set(t.kind, (count.get(t.kind) ?? 0) + 1);
  return [...count].map(([k, n]) => `    ${k}: ${n} 件`).join('\n');
}

// 前の回が止められて残した、自分の写し（%TEMP%\jade-e2e-* のうち、MARK のあるもの）を消す。
//   ほかのセッションの E2E の一時フォルダ（MARK が無い）には触らない。動いている点検（MARK の pid が生きている）の物も消さない
const MARK = 'jade-realdata.pid';

// 印の中身（点検の pid）から、写しの持ち主の点検が終わったか。終わったと言い切れるときだけ真。
//   数として読めない印（空・書きかけ）は、ほかの点検が書いている途中かもしれないので、生きているとみなして消さない
export function markOwnerGone(text, isAlive = pidAlive) {
  const trimmed = String(text).trim();
  if (!/^[1-9]\d*$/.test(trimmed)) return false;
  return !isAlive(Number(trimmed));
}
function pidAlive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (e) {
    // 権限が無いだけ（EPERM）なら、プロセスはある
    return e.code === 'EPERM';
  }
}

// 落ちたときの文（lib.mjs の crashed()）を、画面に出す形にする。panic の文には、メモの本文の一部（字の切り出しの範囲の外、
//   など）が入りうるので、既定では落ちた種類と panic の場所（ファイル:行）だけにする。show（--show-paths）のときは、そのまま
export function crashSummary(why, show) {
  if (show) return why;
  const places = [...String(why).matchAll(/panicked at ([^\s:]+(?::\d+)+)/g)].map((m) => m[1]);
  if (/panic/.test(why)) return `アプリが落ちました（panic${places.length ? `。場所: ${[...new Set(places)].join('、')}` : ''}）`;
  const code = String(why).match(/終了コード (-?\d+)/);
  return code ? `アプリが終わりました（終了コード ${code[1]}）` : 'アプリが落ちました';
}

// 中身を伏せたまま、画面に出してよい例外（文を作るときに、パスや本文を入れていない物）
export class SafeError extends Error {}

// 点検を最後まで回せなかったときの文。予期しない例外の文と e.stack には、仮想パスやメモの中身が乗りうるので、
//   既定では例外の種類だけを出す。SafeError（自分で伏せて作った文）は、そのまま出す
export function unexpectedText(e, show) {
  if (show) return e?.stack || String(e);
  if (e instanceof SafeError) return e.message;
  return `予期しない例外（${e?.name ?? typeof e}）。詳しくは --show-paths を付けて回し直す`;
}

async function removeStaleCopies() {
  let removed = 0;
  for (const name of readdirSync(tmpdir())) {
    if (!name.startsWith('jade-e2e-')) continue;
    const dir = join(tmpdir(), name);
    const mark = join(dir, MARK);
    if (!existsSync(mark)) continue;
    if (!markOwnerGone(readFileSync(mark, 'utf8'))) continue;
    try {
      await rm(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
      removed++;
    } catch (e) {
      // 点検の node を強く止めると、起こしたアプリが残って写しをつかんでいることがある。消せなければ知らせて続ける
      console.error(`前の回が残した写しを消せません（${dir}。残ったアプリ jade-gpui.exe を止めてから、もう一度回してください）: ${e.code ?? e.message}`);
    }
  }
  if (removed) console.log(`前の回が残した写しを ${removed} 個消しました（%TEMP%\\jade-e2e-*）`);
}

async function main() {
  SHOW_PATHS = process.argv.includes('--show-paths');
  const src = sourceDir();
  if (!src) {
    console.log('実データの点検: フォルダが指定されていないので、飛ばします（引数・JADE_REAL_VAULT）');
    return 0;
  }
  if (!existsSync(src) || !statSync(src).isDirectory()) {
    console.error(`実データの点検: フォルダがありません${SHOW_PATHS ? `: ${src}` : ''}`);
    return 1;
  }
  const quick = process.argv.includes('--quick');
  const limit = Number(argValue('--limit') ?? Infinity);
  await removeStaleCopies();
  let before = null;
  const app = await App.launch({
    prefs: { treeExts: IMAGE_EXTS },
    beforeStart: (a) => {
      // 自分の写しの印（止められて残ったときに、次の回が消す。removeStaleCopies）
      writeFileSync(join(a.dir, MARK), String(process.pid));
      cpSync(src, a.vault, { recursive: true, filter: (p) => !SKIP_DIRS.has(basename(p)) });
      before = snapshot(a.vault);
    },
  });
  // Ctrl+C・止められたときも、アプリを止めて写しを消す（lib.mjs が exit のときに、動いているアプリを止めて一時フォルダを消す。
  //   シグナルで終わると exit の処理が回らないので、exit を通す）
  for (const sig of ['SIGINT', 'SIGTERM', 'SIGBREAK']) process.on(sig, () => process.exit(130));
  const c = new Checker(app, before);
  const times = [];
  const skipped = [];
  try {
    const s = await c.drainErrors(null, '起動');
    const memos = s.memos.slice(0, limit);
    const imageRe = new RegExp(`\\.(${IMAGE_EXTS.split(' ').join('|')})$`, 'i');
    const images = [...before.keys()].filter((rel) => imageRe.test(rel)).map((rel) => `vault/${rel}`);
    console.log(`実データの点検: メモ ${memos.length} 件・画像と SVG ${images.length} 件（複製した ${before.size} 個のファイルのうち）${quick ? '。開く・保存し直すだけ' : ''}`);
    for (const m of memos) {
      if (m.broken) {
        // UTF-8 として読めないファイルは、開くと閲覧専用で、保存しない作り。開いて落ちないことと、ファイルが変わらないことだけを見る
        await open(c, m.file);
        await c.drainErrors(c.rel(m.file), '読めない文字コードのメモを開く');
        c.checkUnchanged(c.rel(m.file), '読めない文字コードのメモを開く');
        skipped.push({ kind: 'UTF-8 として読めないので、開くだけにした', text: c.rel(m.file) });
        continue;
      }
      const r = await checkMemo(c, m, quick);
      times.push({ file: c.rel(m.file), ms: r.ms });
      if (r.skipped) skipped.push({ kind: r.skipped, text: `${c.rel(m.file)}: ${r.skipped}` });
      if (app.crashed()) throw new SafeError(`点検の途中で落ちました${SHOW_PATHS ? `（${c.rel(m.file)}）` : ''}: ${crashSummary(app.crashed(), SHOW_PATHS)}`);
    }
    await checkFiles(c, images, skipped);
    times.sort((a, b) => b.ms - a.ms);
    const slow = times.filter((t) => t.ms > SLOW_MS);
    const name = (t) => (SHOW_PATHS ? `${t.file}（${Math.round(t.ms)}ms）` : `${Math.round(t.ms)}ms`);
    console.log(`  開いた: ${times.length} 件。いちばん遅い: ${times[0] ? name(times[0]) : '-'}`);
    if (slow.length) console.log(`  開くのが ${SLOW_MS}ms より遅いメモ: ${slow.length} 件（${slow.map(name).join('、')}）`);
    if (c.rewrites.length) console.log(`  Electron 版と同じ規則で書き直したファイル（問題ではない。元のバイトとは違う）:\n${listOut(c.rewrites)}`);
    if (skipped.length) console.log(`  一部を飛ばしたメモ:\n${listOut(skipped)}`);
  } finally {
    // 閉じるときの保存・後片付けで落ちた・ファイルを書き換えた、も問題にする
    try {
      await app.close({ keep: true });
      c.checkUnchanged(null, '閉じる');
    } catch (e) {
      c.problem('閉じる: 閉じるときの問題', `閉じるときに: ${e.message.split('\n')[0]}`);
    }
    await app.cleanup();
  }
  if (c.problems.length) {
    console.error(`\n実データの点検で、問題が ${c.problems.length} 件見つかりました${SHOW_PATHS ? '' : '（パスと中身を見るときは --show-paths）'}:\n${listOut(c.problems)}`);
    return 1;
  }
  console.log(`  問題はありません（開いた本文はファイルと同じ・エラー無し・保存し直し${quick ? '' : '・ステータス・タグ・名前の往復'}でファイルは変わらない）`);
  return 0;
}

// 単体テスト（tools/realdata/run.test.mjs）が関数だけを読むときは、点検を回さない
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().then(
    (code) => process.exit(code),
    (e) => {
      console.error(`\n実データの点検を最後まで回せませんでした: ${unexpectedText(e, SHOW_PATHS)}`);
      process.exit(1);
    },
  );
}
