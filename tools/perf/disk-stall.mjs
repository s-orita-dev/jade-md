// ディスクを遅く見せかけて（JADE_E2E_SLOW_DISK_MS。既定 300ms）、操作ごとに、画面のスレッドが何 ms 止まるか・その間に画面のスレッドで
//   何をしていたか（e2e/mod.rs の stall の detail。jank.rs の区間）を表にする（R162）。画面のスレッドでディスクを待っている所を洗い出す道具。
//   使い方: node tools/perf/disk-stall.mjs（SLOW=0 で遅れ無し。release 版を使う。窓は出さない）
import { App } from '../e2e/lib.mjs';
const SLOW = process.env.SLOW ?? '300';
const files = {};
for (let i = 0; i < 200; i++) files[`束/メモ${i}.md`] = `# メモ${i}\n本文 #タグ${i % 10} [[メモ${(i + 1) % 200}]]\n`;
files['相手.md'] = '# 相手\n[[主]] へ\n';
files['主.md'] = '# 主\n本文\n';
const app = await App.launch({ files, prefs: { autoSave: true, autoSaveDelay: 0.5 }, env: { JADE_E2E_SLOW_DISK_MS: SLOW } });
const settle = (ms = 900) => new Promise((r) => setTimeout(r, ms));
const rows = [];
async function measure(name, fn) {
  await settle(400);
  await app.send('stall', { reset: true });
  try { await fn(); } catch (e) { rows.push('| '+name+' | 失敗 | '+e.message.split(String.fromCharCode(10))[0]+' | |'); return; }
  await settle();
  const d = await app.send('stall', { reset: true, detail: true });
  const top = (d.spans ?? []).filter(([, depth]) => depth <= 1).map(([n, depth, , ms]) => `${depth ? '　' : ''}${n} ${ms}`).join('／');
  rows.push(`| ${name} | ${d.ms.toFixed(0)} | ${top || '―'} | ${d.other_ms} |`);
}
try {
  await app.area('core', 'open', { file: 'vault/主.md' });
  await measure('保存（Ctrl+S）', async () => { await app.select(4); await app.type('あ'); await app.key('Ctrl+S'); await app.waitFor((s) => !s.doc.dirty, { timeout: 8000 }); });
  await measure('自動保存（打って 0.5 秒）', async () => { await app.type('い'); await app.waitFor((s) => !s.doc.dirty, { timeout: 8000 }); });
  await measure('下書き（打つだけ）', async () => { await app.setPrefs({ autoSave: false }); await settle(300); await app.type('う'); await settle(1500); });
  await measure('メモを開く（タブ）', async () => { await app.area('core', 'open', { file: 'vault/相手.md' }); });
  // ここから 4 つは、ディスクに何も書かない操作（画面のスレッドでディスクを読むと、書いている間に待つ。R175 の Box の場所）
  await measure('右クリックのメニュー（フォルダ）', async () => { await app.rightClick('row:dir:vault/束'); await app.waitFor((s) => Object.keys(s.targets).some((k) => k.startsWith('menu:')), { timeout: 8000 }); await app.key('Escape'); });
  await measure('コマンドパレット（Ctrl+Shift+P）', async () => { await app.key('Ctrl+Shift+P'); await app.waitFor((s) => s.quick !== null, { timeout: 8000 }); await app.key('Escape'); });
  await measure('メモを探す（Ctrl+P）', async () => { await app.key('Ctrl+P'); await app.waitFor((s) => s.quick !== null, { timeout: 8000 }); await app.key('Escape'); });
  await measure('タブを替える（Ctrl+Tab）', () => app.key('Ctrl+Tab'));
  await measure('サイドバーを閉じる・開く', async () => { await app.key('Ctrl+Shift+B'); await settle(300); await app.key('Ctrl+Shift+B'); });
  await measure('字の大きさ（Ctrl+=）', () => app.zoom(1));
  await measure('一覧を検索する（打つ）', async () => { await app.key('Ctrl+Shift+F'); await app.type('メモ1'); await settle(300); await app.key('Escape'); });
  await measure('一覧の読み直し', () => app.area('perf', 'reload'));
  await measure('外のアプリで書き換え（開いているメモ）', async () => { app.write('相手.md', '# 相手\n外で書き換え\n'); await app.waitFor((s) => s.doc?.text?.includes('外で書き換え'), { timeout: 8000 }); });
  await measure('ステータスを変える', () => app.command('このメモのステータス: 進行中'));
  await measure('新規メモ → 打つ → 保存', async () => { await app.key('Ctrl+N'); await app.type('新しいメモの題'); await app.key('Ctrl+S'); await app.waitFor((s) => s.doc && !s.doc.dirty, { timeout: 8000 }); });
  await measure('名前の変更', async () => { await app.area('core', 'open', { file: 'vault/主.md' }); await app.key('Ctrl+S'); await app.waitFor((s) => !s.doc.dirty, { timeout: 8000 }); await app.command('このメモの名前を変更'); await app.key('Ctrl+A'); await app.type('主2'); await app.key('Enter'); await app.waitFor((s) => s.ask || s.doc?.file === 'vault/主2.md', { timeout: 8000 }); const s = await app.state(); if (s.ask) await app.answer('リンクを書き換える'); });
  await measure('キー Home・End・PageDown', async () => { await app.key('Home'); await app.key('End'); await app.key('PageDown'); });
  console.log(`遅れ ${SLOW}ms\n| 操作 | 止まり ms | 画面のスレッドの仕事（深さ 0・1、ms） | 区間に入っていない ms |\n|---|---|---|---|\n${rows.join('\n')}`);
} finally { await app.close(); }
