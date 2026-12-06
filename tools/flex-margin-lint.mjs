// 縮まない物（flex_none・flex_shrink_0）に負の余白（.ml(px(-2.))・.mr(-x) など）を付けるのを止める。
//   taffy 0.9 は、幅の決まっていない所（横にスクロールする並びの中など、幅を MaxContent・MinContent で渡される所）で
//   容器の中身の幅を計るとき（flexbox.rs の determine_container_main_size）、縮まない物の負の余白を「物の中の幅 × 余白」として
//   足す（2 か所の scaled_shrink_factor の式が違う）。容器は中身より小さくなり、後ろの物が容器の外へはみ出す。
//   2.4.0 で、同じ名前のタブのフォルダ名の見分け（flex_none と ml(-2)。帯は横にスクロールする）が、タブの幅を
//   「見分けの幅 × 2 − 2」だけ小さくし、題が潰れ、閉じるボタンがタブの外に出た（docs/regressions.md の R121）。
//   直し方: 縮む物にする（Electron 版の既定の flex-shrink: 1。式が合う）か、負の余白をやめて隣との間（gap・pl）で取る。
//   幅の決まった所で組むので当たらない所は、同じ行か 1 つ上の行に「// flex-margin-lint: 理由」と書く。
//
//   node tools/flex-margin-lint.mjs   apps/jade-gpui/src の .rs を見る（関門 ①。tools/gate.ps1）。見つければ ファイル:行 を出して終了コード 1
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(fileURLToPath(new URL('.', import.meta.url)), '..');
// 負の余白（px(-…)・-変数・-数）
const NEG_MARGIN = /\.m[lrxytb]?\(\s*(?:px\(\s*)?-/;
const NO_SHRINK = /\.flex_none\(\)|\.flex_shrink_0\(\)|\.flex_shrink\(\s*0(?:\.0*)?\s*\)/;
const ALLOW = 'flex-margin-lint:';

const indentOf = (l) => l.length - l.trimStart().length;

/** 1 つのファイルの中身から、縮まない物に負の余白を付けた行（1 から数える）を返す */
export function findInSource(text) {
  const lines = text.split(/\r?\n/);
  const out = [];
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const m = NEG_MARGIN.exec(line);
    if (!m || line.trimStart().startsWith('//')) continue;
    if (line.includes(ALLOW) || (lines[i - 1] ?? '').includes(ALLOW)) continue;
    // 同じ行の中の、その余白を付けた物の呼び出しの並び（直前の div() から、次の div() まで）
    const before = line.slice(0, m.index);
    const start = Math.max(0, before.lastIndexOf('div()'));
    const nextDiv = line.indexOf('div()', m.index);
    const chain = [line.slice(start, nextDiv < 0 ? undefined : nextDiv)];
    // 行の頭が「.」の呼び出しなら、同じ字下げで並ぶ上下の「.」の行も同じ物の呼び出し（深い字下げは子の中身なので飛ばす）
    if (line.trimStart().startsWith('.')) {
      const ind = indentOf(line);
      for (const dir of [-1, 1]) {
        for (let j = i + dir; j >= 0 && j < lines.length; j += dir) {
          const t = lines[j];
          if (!t.trim() || t.trimStart().startsWith('//')) continue;
          const k = indentOf(t);
          if (k > ind) continue;
          if (k === ind && t.trimStart().startsWith('.')) {
            // 「.child(div()…)」の中は子の呼び出しなので、子を足す所より前だけを見る
            chain.push(t.split(/\.child(?:ren)?\(/)[0]);
            continue;
          }
          // 字下げが浅い行は、上なら呼び出しの頭（div() など）。そこで終わる
          if (dir < 0) chain.push(t.slice(Math.max(0, t.lastIndexOf('div()'))));
          break;
        }
      }
    }
    if (chain.some((c) => NO_SHRINK.test(c))) out.push(i + 1);
  }
  return out;
}

function rustFiles(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...rustFiles(p));
    else if (name.endsWith('.rs')) out.push(p);
  }
  return out;
}

/** リポジトリの apps/jade-gpui/src を見る。[{ file, line, text }] */
export function scan(root = ROOT) {
  const found = [];
  for (const f of rustFiles(join(root, 'apps', 'jade-gpui', 'src'))) {
    const text = readFileSync(f, 'utf8');
    const lines = text.split(/\r?\n/);
    for (const n of findInSource(text)) found.push({ file: relative(root, f).replaceAll('\\', '/'), line: n, text: lines[n - 1].trim() });
  }
  return found;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const found = scan();
  if (found.length) {
    console.log('縮まない物（flex_none・flex_shrink_0）に負の余白を付けています。taffy が容器の幅を小さく計ります（R121）。');
    console.log('縮む物にするか、余白を隣との間で取ってください。容器の幅が決まっている所は「// flex-margin-lint: 理由」:');
    for (const f of found) console.log(`  ${f.file}:${f.line}  ${f.text.slice(0, 100)}`);
    process.exit(1);
  }
  console.log('縮まない物の負の余白: 無し');
}
