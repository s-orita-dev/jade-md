// parity-command-check.mjs が、わざと入れた差をそれぞれ見つけるかを確かめる。
// jade-gpui の .rs と対応表を一時フォルダに写し、1 か所ずつ壊して実行する。
// 使い方: node tools/parity-command-check.test.mjs（Electron 版が C:\projects\Jade か JADE_DIR に要る）
import { cpSync, mkdtempSync, readFileSync, readdirSync, writeFileSync, rmSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { tmpdir } from 'node:os';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const tool = join(root, 'tools', 'parity-command-check.mjs');
const tableSrc = join(root, 'docs', 'parity-commands.tsv');

function run(gpui, table) {
  const r = spawnSync(process.execPath, [tool, '--gpui', gpui, '--table', table], { encoding: 'utf8' });
  return { code: r.status, out: r.stdout + r.stderr };
}
function fresh() {
  const dir = mkdtempSync(join(tmpdir(), 'parity-cmd-'));
  cpSync(join(root, 'apps', 'jade-gpui', 'src'), join(dir, 'apps', 'jade-gpui', 'src'), { recursive: true });
  cpSync(join(root, 'crates', 'jade-core', 'src'), join(dir, 'crates', 'jade-core', 'src'), { recursive: true });
  cpSync(tableSrc, join(dir, 'table.tsv'));
  return dir;
}
// 名前・項目名は、どこかの .rs に文字列があれば「ある」とするので、写したもの全部から消す
function editAll(dir, from, to) {
  let hit = false;
  for (const f of readdirSync(dir, { recursive: true })) {
    const p = join(dir, f);
    if (!p.endsWith('.rs')) continue;
    const text = readFileSync(p, 'utf8');
    if (text.includes(from)) writeFileSync(p, text.replaceAll(from, to)), (hit = true);
  }
  if (!hit) throw new Error(`書き換える所がありません: ${from}`);
}
function edit(file, from, to) {
  const text = readFileSync(file, 'utf8');
  if (!text.includes(from)) throw new Error(`書き換える所がありません: ${from}`);
  writeFileSync(file, text.replace(from, to));
}

const cases = [
  {
    name: '今のままなら差は無い',
    change: () => {},
    expect: (r) => r.code === 0 && r.out.includes('対応表に無い 0'),
  },
  {
    name: 'キーの割り当てを消すと、そのキーが出る',
    change: (d) => edit(join(d, 'apps/jade-gpui/src/app/mod.rs'), 'KeyBinding::new("ctrl-shift-b", ToggleSidebar, None),', ''),
    expect: (r) => r.code === 1 && /対応表に無い: key\tCtrl\+Shift\+B\t/.test(r.out),
  },
  {
    name: 'キーを変えると、Electron 版のキーが出る',
    change: (d) => edit(join(d, 'apps/jade-gpui/src/editor/mod.rs'), '"ctrl-shift-k", DeleteLine', '"ctrl-alt-k", DeleteLine'),
    expect: (r) => r.code === 1 && /対応表に無い: key\tCtrl\+Shift\+K\t/.test(r.out),
  },
  {
    name: 'メニューの名前を消すと、その名前が出る',
    change: (d) => edit(join(d, 'apps/jade-gpui/src/app/menus.rs'), '"他のタブを閉じる（ピン留め以外）"', '"他を閉じる"'),
    expect: (r) => r.code === 1 && r.out.includes('対応表に無い: label\t他のタブを閉じる（ピン留め以外）'),
  },
  {
    name: '設定の項目名を消すと、その項目名が出る',
    change: (d) => editAll(d, '"autoSaveDelay"', '"autoSaveWait"'),
    expect: (r) => r.code === 1 && r.out.includes('対応表に無い: pref\tautoSaveDelay'),
  },
  {
    name: '対応表の jade-gpui 側の名前が無くなると、表の問題が出る',
    change: (d) => editAll(d, '"共有モードを終了"', '"共有をやめる"'),
    expect: (r) => r.code === 1 && r.out.includes('jade-gpui 側の「共有モードを終了」が見つかりません'),
  },
  {
    name: 'Electron 版に無い行を対応表に書くと、表の問題が出る',
    change: (d) => writeFileSync(join(d, 'table.tsv'), readFileSync(join(d, 'table.tsv'), 'utf8') + 'label\t存在しない項目\t−\tテスト\n'),
    expect: (r) => r.code === 1 && r.out.includes('Electron 版に無くなりました: label 存在しない項目'),
  },
  {
    name: '対応表の列が足りないと、表の問題が出る',
    change: (d) => writeFileSync(join(d, 'table.tsv'), readFileSync(join(d, 'table.tsv'), 'utf8') + 'label\t保存\n'),
    expect: (r) => r.code === 1 && r.out.includes('列が足りません'),
  },
  {
    name: 'jade-gpui のフォルダが無ければ、一致とは言わずに失敗する',
    change: (d) => rmSync(join(d, 'apps'), { recursive: true }),
    expect: (r) => r.code !== 0 && !r.out.includes('対応表に無い 0'),
  },
];

let failed = 0;
for (const c of cases) {
  const dir = fresh();
  try {
    c.change(dir);
    const r = run(dir, join(dir, 'table.tsv'));
    const ok = c.expect(r);
    console.log(`${ok ? 'ok  ' : 'NG  '} ${c.name}`);
    if (!ok) failed++, console.log(r.out.split('\n').slice(-8).join('\n'));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
console.log(failed ? `${failed} 件が失敗` : 'すべて通った');
process.exit(failed ? 1 : 0);
