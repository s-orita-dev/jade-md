// 荒いデータの見本の Vault を作る。長い名前・多い件数・深い階層で、欄からのはみ出しや重なりを見つけるためのもの。
//   使い方: node tools/visual/stress-vault.mjs <出力先のフォルダ>
//   中身は毎回同じ（乱数を使わない）。撮り比べ（stress.ps1）が一時フォルダに作って使う。
import fs from 'node:fs';
import path from 'node:path';

const out = process.argv[2];
if (!out) {
  console.error('出力先のフォルダを渡してください');
  process.exit(1);
}
const write = (rel, text) => {
  const file = path.join(out, rel);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
};

// 長いタグ（階層のあるものと、空白の無い長い英字）
const tags = [];
for (let i = 0; i < 40; i++) {
  tags.push(i % 3 === 0 ? `プロジェクト/とても長い名前のタグその${i}/下位の区分/さらに下` : `tag-with-a-very-long-english-name-number-${i}`);
}
const longName = (i) => `別のメモとても長い名前のメモでリンクの欄に収まらない${i}`;
const longWord = 'supercalifragilisticexpialidocious_without_spaces';

// 長い見出し 60 個（5 段）・長いタグ 25 個・長いリンク・幅の広い表・折り返せない長い行
let body = `---\ntags: [${tags.slice(0, 25).join(', ')}]\nstatus: active\n---\n\n`;
for (let i = 1; i <= 60; i++) {
  const level = (i % 5) + 1;
  body += `${'#'.repeat(level)} 見出し${i} これはとても長い見出しで、情報パネルの幅には収まらない長さの文になっています ${longWord}_${i}\n\n`;
  body += `本文 ${i} #${tags[i % 40]} [[${longName(i % 7)}]]\n\n`;
}
body += `| 列1 | とても長い見出しの列で、欄の幅には収まらない長さです | 列3 | 列4 | 列5 | 列6 | 列7 | 列8 |\n|---|---|---|---|---|---|---|---|\n`;
body += `| あ | ${longWord}_${longWord} | 123 | い | う | え | お | か |\n\n`;
body += `https://example.com/${'very-long-path-segment/'.repeat(12)}index.html\n\n`;
body += '```js\n' + `const veryLongLine = "${'x'.repeat(240)}";\n` + '```\n';
write('ノート/長いメモ.md', body);

for (let i = 0; i < 7; i++) {
  write(
    `ノート/${longName(i)}.md`,
    `---\ntags: [${tags.slice(i * 5, i * 5 + 8).join(', ')}]\n---\n\n[[長いメモ]] へのリンクです。この行はとても長くて、バックリンクの欄の幅には収まらない長さの文になっています ${'あ'.repeat(80)}\n`,
  );
}

// 件数の多い一覧（スクロールバー・件数の表示）。ステータスは 4 種を順に付ける
const statuses = ['active', 'on-hold', 'done', 'dropped', ''];
for (let i = 1; i <= 300; i++) {
  const n = String(i).padStart(3, '0');
  const st = statuses[i % 5];
  write(`一覧/メモ-${n}.md`, `${st ? `---\nstatus: ${st}\n---\n\n` : ''}# メモ ${n}\n\n本文 ${n} #${tags[i % 40]}\n`);
}

// 深い階層と、長いフォルダ名（ツリーの字下げ・パンくず）
const deep = ['深い階層', 'とても長い名前のフォルダでサイドバーの幅に収まらない', '三段目', '四段目', '五段目', '六段目', '七段目', '八段目'];
write(`${deep.join('/')}/いちばん深いメモ.md`, '# いちばん深いメモ\n\n本文\n');

console.log(`荒いデータの Vault を作りました: ${out}`);
