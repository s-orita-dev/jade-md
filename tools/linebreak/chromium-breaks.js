// Electron 版（Chromium）が、どの文字の前後で折り返すかを取り出す（jade-gpui の行の折り返しの規則の正解にする）。
//   Electron 版の E2E の道具（<Jade>/test/e2e/lib.js の App）で起動し、本文の編集欄（CodeMirror の .cm-lineWrapping）と
//   同じ折り返しの指定（white-space: break-spaces・word-break: break-word・overflow-wrap: anywhere）の欄で、文字の位置を読む。
//   ・行頭に来られるか: 「ああああ」の直後に X を置き、4 文字ちょうどの幅にする。X の前で折り返せないなら、前の「あ」も次の行へ移る
//   ・行末に来られるか: 「あああ」の直後に X を置き、4 文字ちょうどの幅にする。X の後で折り返せないなら、X の前で折り返す
//   設定・キャッシュは一時フォルダに置き、%APPDATA%\Jade には触れない。窓は表示しない。
//
// 使い方: node tools/linebreak/chromium-breaks.js --jade C:\projects\Jade --out <JSON の置き場>
const fs = require('fs');
const path = require('path');

const args = Object.fromEntries(process.argv.slice(2).reduce((a, v, i, all) => (i % 2 ? a : [...a, [v.replace(/^--/, ''), all[i + 1]]]), []));
for (const k of ['jade', 'out']) if (!args[k]) throw new Error(`--${k} がありません`);

// 調べる文字（行頭・行末の禁則にかかりうるもの、小書きの仮名、長音、ASCII の記号、全角の記号）
const CHARS = [
  ...'、。，．・：；？！゛゜ヽヾゝゞ々〻ー〜～‐–—…‥',
  ...'ぁぃぅぇぉっゃゅょゎゕゖァィゥェォッャュョヮヵヶㇰㇱㇲㇳㇴㇵㇶㇷㇸㇹㇺㇻㇼㇽㇾㇿ',
  ...'）］｝」』】〕〉》〙〗〟’”｠»',
  ...'（［｛「『【〔〈《〘〖〝‘“｟«',
  ...')]}>,.:;!?\'"%-/\|&*+=#@$^_~`(<[{',
  ...'あア漢aA1 ',
  '\u3000', '\u00a0',
];

async function main() {
  const { App } = require(path.join(args.jade, 'test', 'e2e', 'lib.js'));
  const app = await App.launch({ files: { 'メモ.md': 'x' } });
  try {
    const result = await app.run((chars) => {
      const box = document.createElement('div');
      Object.assign(box.style, {
        position: 'absolute', left: '0', top: '0', fontSize: '20px', lineHeight: '30px',
        whiteSpace: 'break-spaces', wordBreak: 'break-word', overflowWrap: 'anywhere',
        // 全角・半角の幅が決まった字体にする（字体によって、全角の記号が「あ」より広く、幅の試しが狂った）
        fontFamily: '"MS Gothic"', padding: '0', margin: '0',
      });
      document.body.append(box);
      // 「ああああ」の幅（4 文字分）
      const em = (() => { box.style.width = 'auto'; box.style.whiteSpace = 'pre'; box.textContent = 'ああああ'; const w = box.getBoundingClientRect().width; box.style.whiteSpace = 'break-spaces'; return w; })();
      // 文字ごとの行の番号（同じ高さに並ぶ文字は同じ行）
      const lines = (text, width) => {
        box.style.width = `${width}px`;
        box.textContent = text;
        const node = box.firstChild;
        const r = document.createRange();
        const tops = [];
        for (let i = 0; i < text.length; i++) {
          r.setStart(node, i);
          r.setEnd(node, i + 1);
          const rects = r.getClientRects();
          tops.push(rects.length ? Math.round(rects[rects.length - 1].top) : null);
        }
        const uniq = [...new Set(tops.filter((t) => t !== null))].sort((a, b) => a - b);
        return tops.map((t) => (t === null ? null : uniq.indexOf(t)));
      };
      const out = [];
      for (const x of chars) {
        // 行頭: ああああX ああ → X の前で折り返せれば、4 文字目の「あ」は 1 行目のまま
        const s1 = `ああああ${x}ああ`;
        const l1 = lines(s1, em + 0.5);
        // 行末: あああX あああ → X の後で折り返せれば、X は 1 行目に残る（X が 1 文字分より広いときは測れない）
        const s2 = `あああ${x}あああ`;
        const l2 = lines(s2, em + 0.5);
        out.push({ ch: x, code: x.codePointAt(0).toString(16), startOk: l1[3] === 0 && l1[4] === 1, startLines: l1, endOk: l2[3] === 0, endLines: l2 });
      }
      // 英数の並び: 単語の中では、その単語が 1 行に入らないときだけ折り返す（overflow-wrap: anywhere）
      const words = {};
      for (const t of ['ああabcdefghij', 'ああ12345678', 'あ abc def', 'ああ1,234.5', 'ああhttps://example.com/a', 'ああ(abc)', 'ああ「abc」', 'あああ100%', 'ああ$100']) {
        words[t] = { w3: lines(t, em * 0.75 + 0.5), w4: lines(t, em + 0.5) };
      }
      return { em, chars: out, words };
    }, CHARS);
    fs.mkdirSync(path.dirname(args.out), { recursive: true });
    fs.writeFileSync(args.out, JSON.stringify(result, null, 1));
    console.log(`書きました: ${args.out}（${result.chars.length} 文字）`);
  } finally {
    await app.close();
  }
}

main().then(() => process.exit(0), (e) => { console.error(e.stack || String(e)); process.exit(1); });
