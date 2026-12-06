// Vault のメモのファイルを書く・動かす・消す・作る呼び出しが、保存の列（save_queue::write の中）の外に無いかを見る（R162 の 3）。
//   列の外でファイルを動かすと、列で待っている書き込みが、動かす前の道に書いて古い場所に作り直す（save-async のレビューの重要 1・2）。
//   見る物: メモを書く口（save_memo・save_memo_in・save_memo_with_history・save_memo_keeping）・ファイルを移す口（image_store::move_file）・
//   ごみ箱と戻す口（delete::to_trash・move_to_trash・restore）と、std::fs の書く・動かす・消す・作る呼び出し。
//   許すのは、save_queue::write( の閉じ括弧までの中と、Vault の外（APPDATA の下・書き出し先）だけを書くファイル（ALLOWED_FILES。理由つき）。
//   テストのモジュール（#[cfg(test)] の mod）の中は見ない。
//   使い方: node tools/vault-write-lint.mjs [ディレクトリ]（既定 apps/jade-gpui/src）。見つけたら 1 行ずつ出して、終了コード 1
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = join(fileURLToPath(new URL('.', import.meta.url)), '..');

// Vault のメモを書く・動かす・消す口
const VAULT_CALL = /\b(?:import_apply::apply_one|write_one|history_move::save_memo(?:_in)?|save_memo_with_history|save_memo_keeping|image_store::move_file|delete::to_trash|delete::move_to_trash|delete::restore)\s*\(/;
// std::fs の書く・動かす・消す・作る呼び出し
const FS_CALL = /\b(?:std::)?fs::(?:write|rename|remove_file|remove_dir|remove_dir_all|create_dir|create_dir_all|copy)\s*\(/;

// Vault の外だけを書くファイル（apps/jade-gpui/src からの道 → 理由）。関数の名前ではなく、書く場所で決める
export const ALLOWED_FILES = {
  'ui_state.rs': 'APPDATA\\jade-gpui\\ui-state.json（画面の状態）',
  'scan_cache.rs': 'APPDATA\\jade-gpui\\cache（読み込みの控え）',
  'errlog.rs': 'APPDATA\\jade-gpui\\logs（記録）',
  'prefs.rs': 'APPDATA\\jade-gpui の設定',
  'history_move.rs': '書く口の定め（Vault を書く save_memo_in は、呼ぶ側を見る）・APPDATA の履歴',
  'save_queue.rs': '保存の列そのもの',
  'delete.rs': 'ごみ箱と戻す口の定め（呼ぶ側を見る）',
  'image_store.rs': '画像の口の定め（呼ぶ側を見る）',
  'migrate.rs': '起動の前の APPDATA の移し替え',
  'e2e_outside.rs': 'E2E のときだけの、APPDATA の中のごみ箱',
  'app/export_ops.rs': '書き出し（ユーザーが選んだ書き出し先）',
  'editor/scaled_images.rs': 'APPDATA の画像の控え',
  'ai_guide.rs': 'AI の案内のファイル（Vault の頭に置く CLAUDE.md・AGENTS.md。メモではない）',
  'app/import_apply.rs': '取り込みの 1 件（apply_one）の定め。保存の列の中からだけ呼ぶ（呼ぶ側 app/import.rs を見る）',
  'app/write_jobs.rs': '一括の書き込みの 1 件（write_one）の定め。保存の列の中からだけ呼ぶ（呼ぶ側を見る）',
  'app/roots_edit.rs': 'フォルダを開くときに、選んだ場所の下にルートのフォルダを作る（まだ Vault のメモではない）',
  'box_link.rs': 'APPDATA\jade-gpui\cache\box（Box Drive の情報の写し）',
  'capture.rs': 'APPDATA の書き留め窓の位置と書きかけ',
  'folder_export.rs': 'フォルダの書き出し（ユーザーが選んだ書き出し先）',
  'main.rs': 'APPDATA の初めての起動の印',
  'resident.rs': 'APPDATA の常駐の印',
  'self_update.rs': '更新のインストーラーの置き場所（APPDATA・一時フォルダ）',
  'webview/assets.rs': 'WebView の一時の置き場所（APPDATA）',
  'webview/engine.rs': 'WebView の書き出し・一時の置き場所',
};

function walk(dir) {
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    return statSync(p).isDirectory() ? walk(p) : p.endsWith('.rs') ? [p] : [];
  });
}

// 1 つのファイルの中で、許されない呼び出しの行（行番号, 中身）
export function findOutsideQueue(text) {
  const out = [];
  const lines = text.split(/\r?\n/);
  let testDepth = null; // #[cfg(test)] の mod の中なら、その始まりの深さ
  let queueDepth = null; // save_queue::write( の中なら、その始まりの深さ
  let depth = 0;
  let pendingTest = false;
  lines.forEach((line, i) => {
    const code = line.replace(/\/\/.*$/, '').replace(/"(?:[^"\\]|\\.)*"/g, '""');
    if (/#\[cfg\(test\)\]/.test(code)) pendingTest = true;
    if (pendingTest && /\bmod\s+\w+/.test(code)) {
      testDepth = depth;
      pendingTest = false;
    }
    if (queueDepth === null && /save_queue::write\s*\(/.test(code)) queueDepth = depth;
    const inTest = testDepth !== null;
    const inQueue = queueDepth !== null;
    if (!inTest && !inQueue && (VAULT_CALL.test(code) || FS_CALL.test(code))) out.push([i + 1, line.trim()]);
    for (const ch of code) {
      if (ch === '{' || ch === '(') depth += 1;
      if (ch === '}' || ch === ')') depth -= 1;
    }
    if (testDepth !== null && depth <= testDepth) testDepth = null;
    if (queueDepth !== null && depth <= queueDepth) queueDepth = null;
  });
  return out;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const root = process.argv[2] ?? join(REPO, 'apps', 'jade-gpui', 'src');
  const bad = [];
  for (const f of walk(root)) {
    const rel = relative(root, f).split(sep).join('/');
    if (ALLOWED_FILES[rel]) continue;
    for (const [n, line] of findOutsideQueue(readFileSync(f, 'utf8'))) bad.push(`${rel}:${n}: ${line}`);
  }
  if (bad.length) {
    console.log(`保存の列（save_queue::write）の外で、Vault のファイルを書く・動かす・消す・作る呼び出しが ${bad.length} 件あります:`);
    for (const b of bad) console.log(`  ${b}`);
    console.log('列に入れてください（save_queue::write の中で行い、書く時に save_queue::resolve で今の道を引く）。Vault の外だけを書くファイルなら、tools/vault-write-lint.mjs の ALLOWED_FILES に理由つきで足してください');
    process.exit(1);
  }
  console.log('保存の列の外で Vault を書く呼び出し: 無し');
}
