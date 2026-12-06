// 単体テストが、本物のエラーの記録（%APPDATA%\jade-gpui\logs\errors.log）に書いていないかを見る。
//   2026-12-02、会社の PC の記録に、cargo test の作り物の失敗（Temp の偽のインストーラーを起こせない）が 11-30 から 6 回残り、
//   ユーザーが不具合として読んだ。記録の置き場所は errlog.rs の dir()（テストでは None）で守っているが、
//   ほかの道で本物に書く物が足されても気づけるよう、単体テストの前後で、本物の記録に増えた行を見る。
//   関門 ②・④ の最後の「レビューの手がかり」で出す（合否には入れない。関門は多くの会話が並んで回すので、直していない枝の
//   cargo test が書いた行を拾って、誤って落ちる）。本物のファイルは読むだけ（書かない・消さない）。
//
//   node tools/errlog-guard.mjs snapshot <印のファイル>   今の記録の大きさを、印のファイルに書く
//   node tools/errlog-guard.mjs check <印のファイル>      印より後に増えた行のうち、テストが書いた物の件数と行を出す（終了コードは 0）
//
// 「テストが書いた物」は、行の source（書いたスレッドの名前）が `モジュール::…::テスト名` の形の物。Rust のテストのスレッドは
// テストの名前（`self_update::tests::…`）で呼ばれる。アプリ自身のスレッドの名前（main・jade-trash など）に `::` は無い。
// 動いている本物の Jade が同じ間に書いた行（source が main など）は数えない
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export function logPath(appdata = process.env.APPDATA) {
  return appdata ? join(appdata, 'jade-gpui', 'logs', 'errors.log') : null;
}

// 記録の今の大きさ（無ければ 0）
export function sizeOf(path) {
  return path && existsSync(path) ? statSync(path).size : 0;
}

// 記録の中身 `buf` の、`from` バイト目より後の行のうち、テストが書いた物（source に `::` を含む）。
// 記録が 1MB を超えて前の世代に回ると、大きさが小さくなる。そのときは全部を見る
export function testLines(buf, from) {
  const start = buf.length >= from ? from : 0;
  const out = [];
  for (const raw of buf.subarray(start).toString('utf8').split('\n')) {
    if (!raw.trim()) continue;
    let rec;
    try {
      rec = JSON.parse(raw);
    } catch {
      continue; // 書きかけの行・形の違う行は、数えない
    }
    if (typeof rec.source === 'string' && rec.source.includes('::')) out.push(rec);
  }
  return out;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const [cmd, mark] = process.argv.slice(2);
  const path = logPath();
  if (!['snapshot', 'check'].includes(cmd) || !mark) {
    console.error('使い方: node tools/errlog-guard.mjs snapshot|check <印のファイル>');
    process.exit(2);
  }
  if (cmd === 'snapshot') {
    mkdirSync(dirname(mark), { recursive: true });
    writeFileSync(mark, String(sizeOf(path)));
    process.exit(0);
  }
  const before = Number(readFileSync(mark, 'utf8'));
  const found = path && existsSync(path) ? testLines(readFileSync(path), before) : [];
  // 関門 ②・④ の最後の「レビューの手がかり」（tools/review-hints.mjs の 1・2）に続く 3 つ目。合否に入れないので、終了コードは 0
  const note = found.length ? '（ほかの会話の枝の行かもしれない）' : '';
  console.log(`3. 単体テストが本物のエラーの記録に書いた行: ${found.length} 件${note}`);
  for (const r of found) console.log(`  ${r.source}  ${String(r.message).slice(0, 160)}`);
}
