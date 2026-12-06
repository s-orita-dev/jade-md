// 突き合わせの結果を 2 つ比べる（直す前と後）。組（本文・選択 | 見える位置, 食い違いの種類, 操作）ごとの件数と、
//   消えた組・減った組・増えた組・新しく出た組を出す。新しく出た組・増えた組があれば終了コード 1
//   node tools/cm-parity/diff.mjs <前.jsonl> <後.jsonl>
import { readFileSync } from 'node:fs';
import { countGroups, report } from './known.mjs';

const read = (f) => readFileSync(f, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
const [beforeFile, afterFile] = process.argv.slice(2);
const r = report(countGroups(read(beforeFile)), countGroups(read(afterFile)));
console.log(r.text);
process.exit(r.bad ? 1 : 0);
