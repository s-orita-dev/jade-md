// Electron 版 Jade の操作の受け口（addEventListener・.onclick = ・CodeMirror の domEventHandlers・main の on('…')）を
// 1 つずつ抜き出し、種類・付いている要素・処理の中で見ているキーとボタンを一覧にする。
// jade-gpui の受け口（on_click・on_mouse_down・on_drag・on_drop・on_scroll_wheel・KeyBinding の文脈など）も種類ごとに数える。
// 要素どうしの対応はコードの形からは決められないので、docs/parity-events.tsv に受け口ごとの状態（済 / 未 / −）を書く。
//   列: ファイル / 行 / 種類 / 要素 / 状態 / jade-gpui の場所 / メモ。ファイル・種類・要素で引き当てる
//   （同じものが同じファイルに複数あれば、要素の後ろに「 #2」のように何番目かを付ける）
// 表に無い受け口、表にあるが Electron 版に無くなった受け口があれば、終了コードを 1 にする。
//
// 使い方: node tools/parity-event-check.mjs [--jade <Electron 版の場所>] [--gpui <jade-rs の場所>] [--table <対応表>]
//           [--list]（全部を出す） [--kinds]（種類ごとの数を両方のアプリで出す）
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const argOf = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);

function walk(dir, ext, skip = []) {
  const out = [];
  for (const name of readdirSync(dir)) {
    if (skip.includes(name)) continue;
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...walk(p, ext, skip));
    else if (p.endsWith(ext)) out.push(p);
  }
  return out;
}
const lineOf = (text, index) => text.slice(0, index).split('\n').length;

// open の位置の括弧（( か {）に対になる閉じ括弧の次の位置。文字列・コメントの中の括弧は数えない
export function matchClose(src, open) {
  const pairs = { '(': ')', '{': '}', '[': ']' };
  const stack = [];
  for (let i = open; i < src.length; i++) {
    const c = src[i];
    if (c === '/' && src[i + 1] === '/') i = src.indexOf('\n', i) < 0 ? src.length : src.indexOf('\n', i);
    else if (c === '/' && src[i + 1] === '*') i = src.indexOf('*/', i + 2) + 1;
    else if (c === "'" || c === '"' || c === '`') {
      for (i++; i < src.length && src[i] !== c; i++) if (src[i] === '\\') i++;
    } else if (pairs[c]) stack.push(pairs[c]);
    else if (c === stack.at(-1)) {
      stack.pop();
      if (!stack.length) return i + 1;
    }
  }
  return src.length;
}

// 処理の中で見ているキー・ボタン・修飾キー
export function inputsOf(body) {
  const keys = new Set();
  for (const m of body.matchAll(/\b(?:e|ev|event)\.(?:key|code)(?:\.toLowerCase\(\))?\s*===?\s*'([^']+)'/g)) keys.add(m[1]);
  for (const m of body.matchAll(/case\s+'([^']+)'\s*:/g)) keys.add(m[1]);
  // { ArrowDown: 1, ArrowUp: -1 }[e.key]
  for (const m of body.matchAll(/\{([^{}]*)\}\[(?:e|ev|event)\.key\]/g)) for (const k of m[1].matchAll(/'?(\w+)'?\s*:/g)) keys.add(k[1]);
  for (const m of body.matchAll(/\[\s*'(Arrow\w+|Home|End|PageUp|PageDown|Enter|Escape|Tab|Delete|Backspace| )'(?:\s*,\s*'([^']+)')*\s*\]\.includes/g)) {
    for (const k of m[0].match(/'([^']+)'/g)) keys.add(k.slice(1, -1));
  }
  const extra = [];
  if (/\.button\s*===?\s*1|\bauxclick\b/.test(body)) extra.push('中ボタン');
  if (/\.button\s*===?\s*2/.test(body)) extra.push('右ボタン');
  if (/\.detail\s*(===?|>=)\s*2/.test(body)) extra.push('ダブルクリック');
  for (const mod of ['ctrlKey', 'shiftKey', 'altKey', 'metaKey']) if (new RegExp(`\\.${mod}\\b`).test(body)) extra.push(mod.replace('Key', ''));
  return [...keys].map((k) => (k === ' ' ? 'Space' : k)).concat(extra);
}

// 種類の分け方（依頼の分け方に合わせる）
export function kindOf(type) {
  if (/^(click)$/.test(type)) return 'click';
  if (/^dblclick$/.test(type)) return 'dblclick';
  if (/^auxclick$/.test(type)) return 'auxclick（中ボタン）';
  if (/^(drag\w*|drop)$/.test(type)) return 'ドラッグ・ドロップ';
  if (/^(pointer\w+|mouse(down|up|move)|lostpointercapture)$/.test(type)) return 'ポインタ（押す・動かす）';
  if (/^(mouseover|mouseout|mouseenter|mouseleave)$/.test(type)) return 'マウスを乗せる';
  if (/^(wheel|scroll)$/.test(type)) return 'wheel・scroll';
  if (/^contextmenu$/.test(type)) return 'contextmenu';
  if (/^(keydown|keyup|keypress|keymap)$/.test(type)) return 'キー';
  if (/^(focus|blur|focusin|focusout)$/.test(type)) return 'focus・blur';
  if (/^(paste|copy|cut)$/.test(type)) return 'paste・copy';
  if (/^(input|change|toggle|compositionend|compositionstart)$/.test(type)) return '入力・変更';
  if (/^(resize|visibilitychange|pagehide|beforeunload|unload|maximize|unmaximize|focus-window)$/.test(type)) return 'ウィンドウ';
  if (/^(close|cancel)$/.test(type)) return 'ダイアログ';
  return 'そのほか';
}

export function electronEvents(jadeDir) {
  const files = walk(join(jadeDir, 'renderer'), '.js', ['vendor', 'node_modules']).concat(walk(join(jadeDir, 'main'), '.js'), [join(jadeDir, 'main.js')]);
  const out = [];
  for (const file of files) {
    const src = readFileSync(file, 'utf8');
    const rel = relative(jadeDir, file).replaceAll('\\', '/');
    const fnBody = (name) => {
      const m = new RegExp(`(?:function\\s+${name}\\s*\\(|(?:const|let)\\s+${name}\\s*=\\s*(?:async\\s*)?\\()`).exec(src);
      if (!m) return '';
      // 中かっこの無いアロー関数（const f = () => x）は、その行だけ
      const arrow = /^[^)]*\)\s*=>\s*(?!\{)/.exec(src.slice(m.index + m[0].length));
      if (arrow) {
        const from = m.index + m[0].length + arrow[0].length;
        return src.slice(from, src.indexOf('\n', from));
      }
      const brace = src.indexOf('{', m.index + m[0].length);
      return brace < 0 ? '' : src.slice(brace, matchClose(src, brace));
    };
    const push = (type, target, index, body) => {
      out.push({ file: rel, line: lineOf(src, index), type, kind: kindOf(type), target: target.replace(/\s+/g, ' ').slice(-50), inputs: inputsOf(body) });
    };
    // x.addEventListener('type', handler)
    for (const m of src.matchAll(/([\w$.()'"`[\]-]*?)\.addEventListener\(\s*'([\w-]+)'/g)) {
      const open = m.index + m[0].indexOf('(', m[0].indexOf('addEventListener'));
      const call = src.slice(open, matchClose(src, open));
      const ref = /^\(\s*'[\w-]+'\s*,\s*([A-Za-z_$][\w$]*)\s*[,)]/.exec(call);
      push(m[2], m[1] || '(?)', m.index, ref ? fnBody(ref[1]) + call : call);
    }
    // x.onclick = handler
    for (const m of src.matchAll(/([\w$.()'"`[\]-]+)\.on(click|dblclick|input|change|keydown|contextmenu|mousedown|wheel|scroll|focus|blur|auxclick)\s*=(?!=)/g)) {
      const rest = src.slice(m.index + m[0].length, m.index + m[0].length + 400);
      push(m[2], m[1], m.index, rest);
    }
    // EditorView.domEventHandlers({ mousedown(e, view) {…}, … })
    for (const m of src.matchAll(/domEventHandlers\(\s*\{/g)) {
      const open = src.indexOf('{', m.index);
      const obj = src.slice(open, matchClose(src, open));
      for (const h of obj.matchAll(/(?:^|[,{]\s*)(\w+)\s*(?:\(|:\s*(?:\(|\w+\s*=>|function))/gm)) {
        if (/^(if|for|while|switch|return|catch)$/.test(h[1])) continue;
        const at = open + h.index;
        const brace = obj.indexOf('{', h.index + h[0].length);
        push(h[1], '編集欄（CodeMirror）', at, brace < 0 ? '' : obj.slice(brace, matchClose(obj, brace)));
      }
    }
    // keymap.of([{ key: 'ArrowDown', run }]) のうち、修飾キーの無いもの（修飾キー付きは parity-command-check.mjs が見る）
    for (const m of src.matchAll(/\{\s*key:\s*'([A-Za-z]+|[A-Z][a-z]+(?:-[A-Z][a-z]+)?)'\s*,\s*run\b/g)) {
      if (/^(Mod|Ctrl|Alt|Shift)-/.test(m[1])) continue;
      push('keymap', '編集欄（CodeMirror）', m.index, `e.key === '${m[1]}'`);
    }
    // main の Electron の受け口: win.on('resize', …) など
    if (rel.startsWith('main')) {
      for (const m of src.matchAll(/([\w$.]+)\.(?:on|once)\(\s*'([\w-]+)'/g)) push(m[2], m[1], m.index, '');
    }
  }
  // 同じファイル・種類・要素が続くときは #2 を付ける
  const seen = new Map();
  for (const e of out) {
    const base = `${e.file}\t${e.type}\t${e.target}`;
    const n = (seen.get(base) ?? 0) + 1;
    seen.set(base, n);
    e.key = n > 1 ? `${base} #${n}` : base;
  }
  return out;
}

// jade-gpui の受け口を種類ごとに数える
const GPUI_KINDS = [
  ['click', /\.on_click\(/g],
  ['dblclick', /click_count\(\)\s*(==|>=)\s*2/g],
  ['auxclick（中ボタン）', /MouseButton::Middle/g],
  ['ドラッグ・ドロップ', /\.on_drag\(|\.on_drop\b|\.on_drag_move\b|ExternalPaths/g],
  ['ポインタ（押す・動かす）', /\.on_mouse_(down|up|move)\(|on_mouse_down_out/g],
  ['マウスを乗せる', /\.on_hover\(|\.hover\(/g],
  ['wheel・scroll', /\.on_scroll_wheel\(|overflow_y_scroll|overflow_x_scroll|track_scroll/g],
  ['contextmenu', /MouseButton::Right/g],
  ['キー', /KeyBinding::new|shifted_symbol_key\(|\.on_key_down\(|\.on_action\(/g],
  ['focus・blur', /on_focus\b|on_blur\b|on_focus_out|on_focus_lost|focus_handle/g],
  ['paste・copy', /read_from_clipboard|write_to_clipboard/g],
  ['ウィンドウ', /observe_window_bounds|on_window_should_close|observe_window_activation|on_window_closed/g],
];
export function gpuiCounts(gpuiRoot) {
  const files = walk(join(gpuiRoot, 'apps', 'jade-gpui', 'src'), '.rs');
  const counts = Object.fromEntries(GPUI_KINDS.map(([k]) => [k, 0]));
  for (const f of files) {
    const text = readFileSync(f, 'utf8');
    for (const [k, re] of GPUI_KINDS) counts[k] += text.match(re)?.length ?? 0;
  }
  return counts;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const jadeDir = argOf('--jade') ?? process.env.JADE_DIR ?? 'C:\\projects\\Jade';
  const gpuiRoot = argOf('--gpui') ?? root;
  const tablePath = argOf('--table') ?? join(root, 'docs', 'parity-events.tsv');
  const events = electronEvents(jadeDir);
  const table = new Map();
  const problems = [];
  readFileSync(tablePath, 'utf8')
    .split(/\r?\n/)
    .slice(1)
    .forEach((line, i) => {
      if (!line.trim()) return;
      const [file, , type, target, state, where = '', note = ''] = line.split('\t');
      if (!file || !type || !target || !['済', '未', '−'].includes(state)) problems.push(`parity-events.tsv ${i + 2} 行目: 列か状態（済 / 未 / −）が正しくありません`);
      else if (state === '−' && !note.trim()) problems.push(`parity-events.tsv ${i + 2} 行目: − には理由（メモ）が要ります`);
      else table.set(`${file}\t${type}\t${target}`, { state, where, note, row: i + 2 });
    });
  const keys = new Set(events.map((e) => e.key));
  for (const [k, row] of table) if (!keys.has(k)) problems.push(`parity-events.tsv ${row.row} 行目: Electron 版に無くなりました: ${k.replaceAll('\t', ' ')}`);
  const unknown = events.filter((e) => !table.has(e.key));
  for (const p of problems) console.log(p);
  const fmt = (e) => `${e.file}\t${e.line}\t${e.type}\t${e.key.split('\t')[2]}\t${e.kind}\t${e.inputs.join(' ')}`;
  for (const e of args.includes('--list') ? events : unknown) console.log(`${table.get(e.key)?.state ? `表で${table.get(e.key).state}` : '表に無い'}\t${fmt(e)}`);
  if (args.includes('--kinds')) {
    const g = gpuiCounts(gpuiRoot);
    console.log('種類\tElectron 版\tうち未\tjade-gpui の受け口の数');
    const kinds = [...new Set(events.map((e) => e.kind).concat(Object.keys(g)))];
    for (const k of kinds) {
      const es = events.filter((e) => e.kind === k);
      console.log(`${k}\t${es.length}\t${es.filter((e) => table.get(e.key)?.state === '未').length}\t${g[k] ?? '-'}`);
    }
  }
  const t = (s) => events.filter((e) => table.get(e.key)?.state === s).length;
  console.log(`Electron 版の受け口 ${events.length} 件: 済 ${t('済')}・未 ${t('未')}・− ${t('−')}・表に無い ${unknown.length}・表の問題 ${problems.length}`);
  process.exit(unknown.length || problems.length ? 1 : 0);
}
