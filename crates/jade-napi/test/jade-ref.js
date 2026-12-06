// 比べる相手: Electron 版 Jade の実際のコード（環境変数 JADE_DIR。既定は jade-rs の隣の Jade）。
//   main/textfile.js は electron に依存しないので、そのまま読む。
//   main/vault.js は electron を読み込むため require できないので、parseFile 関数の部分だけを取り出して使う
//   （写したコードではなく、いま Jade にあるコードと比べるため）
'use strict';

const fs = require('fs');
const path = require('path');

const JADE_DIR = process.env.JADE_DIR || path.join(__dirname, '..', '..', '..', '..', 'Jade');

function load() {
  const vaultJs = path.join(JADE_DIR, 'main', 'vault.js');
  if (!fs.existsSync(vaultJs)) return null;
  const { decodeBuffer } = require(path.join(JADE_DIR, 'main', 'textfile.js'));
  const src = fs.readFileSync(vaultJs, 'utf8');
  const raw = /^const RAW_KEY = .*$/m.exec(src);
  const fn = /^function parseFile\(text\) \{[\s\S]*?^\}$/m.exec(src);
  if (!raw || !fn) throw new Error(`${vaultJs} から parseFile を取り出せません（Jade 側の書き方が変わった可能性）`);
  const parseFile = new Function(`${raw[0]}\n${fn[0]}\nreturn parseFile;`)();
  return { dir: JADE_DIR, decodeBuffer, parseFile };
}

module.exports = { jade: load() };
