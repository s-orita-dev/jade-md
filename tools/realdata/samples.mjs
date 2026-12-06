// 実データの点検（tools/realdata/run.mjs）の見本のフォルダを作る。実 Vault の代わりに、実際にありそうな書き方を集める:
//   BOM あり・なし、CRLF・LF・混在・単独の CR、末尾の改行なし、frontmatter の書き方の揺れ、空のファイル、大きいファイル、
//   UTF-8 でない文字コード、名前に記号や絵文字、リンクの書き方の揺れ（名前を変えて戻すと、リンクも書き換えて戻す）、画像と SVG。
//   Electron 版のリポジトリの docs・help の Markdown も写す（読むだけ。--no-electron で写さない）。
//
//   実行: node tools/realdata/samples.mjs <作るフォルダ>（中身があれば止める）
import { cpSync, existsSync, mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { deflateSync } from 'node:zlib';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ELECTRON = process.env.JADE_ELECTRON_REPO ?? 'C:\\projects\\Jade';

// 1×1 より少し大きい単色の PNG（w×h。RGB）
export function png(w, h, [r, g, b]) {
  const crcTable = Array.from({ length: 256 }, (_, n) => {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    return c >>> 0;
  });
  const crc = (buf) => {
    let c = 0xffffffff;
    for (const x of buf) c = crcTable[(c ^ x) & 0xff] ^ (c >>> 8);
    return (c ^ 0xffffffff) >>> 0;
  };
  const chunk = (type, data) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type, 'latin1'), data]);
    const c = Buffer.alloc(4);
    c.writeUInt32BE(crc(td));
    return Buffer.concat([len, td, c]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8;
  ihdr[9] = 2;
  const row = Buffer.concat([Buffer.from([0]), Buffer.from(Array.from({ length: w }, () => [r, g, b]).flat())]);
  const raw = Buffer.concat(Array.from({ length: h }, () => row));
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

// 大きなメモ（Electron 版の test/perf/bigmemo.js と同じ組み立て。tools/perf/bigmemo.mjs）
import { bigMemo } from '../perf/bigmemo.mjs';

const SJIS_NIHONGO = Buffer.from([0x93, 0xfa, 0x96, 0x7b, 0x8c, 0xea]); // 「日本語」の Shift_JIS

// 相対パス → 中身（文字列は UTF-8 で書く。Buffer はそのまま）
export function sampleFiles() {
  const bom = '\uFEFF';
  return {
    'LF.md': '# LF の見出し\n本文の 1 行目\n本文の 2 行目\n',
    'CRLF.md': '# CRLF の見出し\r\n本文の 1 行目\r\n本文の 2 行目\r\n',
    '混在.md': '# 混在\r\nCRLF の行\nLF の行\r\nもう 1 行\n',
    '単独のCR.md': '# 単独の CR\r古い Mac の改行\r\n続き\n',
    '末尾の改行なし.md': '# 末尾の改行なし\n最後の行',
    'BOM付き.md': `${bom}# BOM 付き\n本文\n`,
    'BOM付きCRLF.md': `${bom}---\r\ntags: [a, b]\r\n---\r\n# BOM と CRLF\r\n本文\r\n`,
    '空.md': '',
    '改行だけ.md': '\n\n',
    '空白だけ.md': '   \n\t\n',
    'fm-基本.md': '---\ntitle: 基本\ntags: [仕事, 会議]\nstatus: active\n---\n本文\n',
    'fm-箇条書きのタグ.md': '---\ntags:\n  - 仕事\n  - "引用つき"\n  - \'単引用\'\n---\n本文\n',
    'fm-文字列のタグ.md': '---\ntags: 仕事, 会議\n---\n本文\n',
    'fm-空.md': '---\n---\n本文\n',
    'fm-空行だけ.md': '---\n\n---\n本文\n',
    'fm-閉じない.md': '---\ntitle: 閉じない\n本文が続く\n',
    'fm-本文なし.md': '---\ntags: [a]\n---',
    'fm-本文なし改行.md': '---\ntags: [a]\n---\n',
    'fm-コメントと入れ子.md': '---\n# コメント\ntitle: "入れ子"\naliases:\n  - 別名\nmeta:\n  author: 誰か\n  date: 2026-11-30\ncreated: 2026-01-01T09:00:00+09:00\n---\n本文\n',
    'fm-知らないステータス.md': '---\nstatus: wip\n---\n知らない値\n',
    'fm-ステータスが最後.md': '---\ntitle: 最後\nstatus: done\n---\n本文\n',
    'fm-CRLF.md': '---\r\ntitle: CRLF の frontmatter\r\nstatus: on-hold\r\n---\r\n本文\r\n',
    'fm-後ろに空白.md': '---  \ntitle: 後ろの空白\n---\n本文\n',
    'fm-途中の区切り.md': '本文の途中に\n---\ntitle: これは frontmatter ではない\n---\n',
    '水平線で始まる.md': '---\n\n本文（frontmatter ではなく水平線）\n',
    '記法の組み合わせ.md': [
      '# 見出し',
      '',
      '**太字**と*斜体*と~~取り消し~~と`コード`と[[LF]]と[[CRLF|別名]]と[[fm-基本#見出し]]と#タグ と $x^2$。',
      '',
      '- [ ] 未完了',
      '- [x] 完了',
      '  - 入れ子',
      '',
      '| 列A | 列B |',
      '|---|---|',
      '| 1 | [[混在]] |',
      '',
      '```js',
      'const a = "``` は閉じない";',
      '```',
      '',
      '> [!NOTE] 補足',
      '> 本文',
      '',
      '![画像](images/赤.png)',
      '![[図.svg]]',
      '<div>HTML</div>',
      '',
      '$$',
      '\\sum_{k=1}^{n} k',
      '$$',
      '',
    ].join('\n'),
    'リンク元.md': '[[LF]] と [[LF|別名]] と [[LF#LF の見出し]] と [[サブ/深い]] と [LF](LF.md) と [[存在しない]]\n',
    'サブ/深い.md': '# 深い所\n[[../LF]] と [[LF]]\n',
    'サブ/さらに/もっと深い.md': '深い\n',
    '名前 (記号) & 印 #1.md': '記号の名前\n',
    '絵文字🎉メモ.md': '絵文字の名前 😀👨‍👩‍👧\n',
    '全角　空白.md': '全角の空白を含む名前\n',
    'ドット.で.区切る.md': 'ドットの名前\n',
    '大きなメモ.md': bigMemo(20000),
    '長い1行.md': `${'長い行の文字。'.repeat(20000)}\n`,
    'タブとゼロ幅.md': '\tタブで始まる\nゼロ幅\u200bの文字\nサロゲート𠀋の字\n結合文字か\u3099\n',
    'Shift_JIS.md': Buffer.concat([Buffer.from('# '), SJIS_NIHONGO, Buffer.from('\n')]),
    'UTF-16LE.md': Buffer.concat([Buffer.from([0xff, 0xfe]), Buffer.from('UTF-16 の本文\n', 'utf16le')]),
    'images/赤.png': png(16, 16, [220, 40, 40]),
    'images/大きい.png': png(1200, 800, [40, 120, 220]),
    '図.svg': '<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect width="200" height="100" fill="#3a7"/><text x="10" y="50">図</text></svg>',
    'viewBoxだけ.svg': '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 400"><circle cx="600" cy="200" r="150" fill="#a37"/></svg>',
    '壊れた.svg': '<svg xmlns="http://www.w3.org/2000/svg"><rect width="10"',
    'メモではない.txt': 'メモではないファイル\n',
  };
}

function main() {
  const out = process.argv[2];
  if (!out) throw new Error('作るフォルダを渡してください: node tools/realdata/samples.mjs <フォルダ>');
  if (existsSync(out) && readdirSync(out).length) throw new Error(`フォルダに中身があります（上書きしない）: ${out}`);
  for (const [rel, data] of Object.entries(sampleFiles())) {
    mkdirSync(dirname(join(out, rel)), { recursive: true });
    writeFileSync(join(out, rel), data);
  }
  let copied = 0;
  if (!process.argv.includes('--no-electron')) {
    for (const sub of ['docs', 'help']) {
      const from = join(ELECTRON, sub);
      if (!existsSync(from)) continue;
      // Markdown と、そこから参照する画像だけを写す（Electron 版のリポジトリは読むだけ）
      cpSync(from, join(out, `electron-${sub}`), { recursive: true, filter: (p) => !/\.[a-z0-9]+$/i.test(p) || /\.(md|png|svg|jpe?g|gif)$/i.test(p) });
      copied++;
    }
  }
  console.log(`見本を作りました: ${out}（${Object.keys(sampleFiles()).length} 個のファイル${copied ? `、Electron 版の docs・help` : ''}）`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
