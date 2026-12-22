// 「コマンドプロンプトと Jade」の節（src/components/CmdPair.tsx）の台本。左のコマンドプロンプト（cmd.exe）で打つコマンドと出る字、
// 右の Jade の絵（src/data/shots.ts の CMD_SHOTS）を、どのコマンドの後で替えるか。
// メモの行は、右の絵を撮った時と同じファイル（site/shots-src/cmd/作業メモ.md）を、ビルドの時に読む（字を手で写さない）。
// 出す字は、cmd.exe で本当にそう出る物（2026-12-12 に、この PC の cmd.exe で echo・type を通して確かめた。日本語の Windows では、
// chcp の出力が「現在のコード ページ: 65001」になる。この PC は英語の表示で「Active code page: 65001」だったので、日本語の字は確かめていない）:
//   - chcp 65001 … コンソールの文字コードを UTF-8 にする。しないと、echo が Shift_JIS で書き、type は UTF-8 のメモを化けて出す
//   - echo 行>> 作業メモ.md … 行を足す（「>>」の前に空白を置くと、その空白も書かれる）。画面には何も出ない
//   - コマンドの後は、次のプロンプトの前に空の行が 1 行出る
const FILES = import.meta.glob<string>("../../shots-src/cmd/*.md", { query: "?raw", import: "default", eager: true })
/** メモの行。初めのファイルは 1 行目だけで、2 行目からを echo で 1 行ずつ足す */
function memoLines(file: string): string[] {
  const text = FILES[`../../shots-src/cmd/${file}`]
  if (text === undefined) throw new Error(`site/shots-src/cmd/${file} が無い`)
  const lines = text.split(/\r?\n/).filter((l) => l !== "")
  if (lines.length !== 4) throw new Error(`${file} の行は 4 行（右の絵 cmd-0〜cmd-3 と合わせる）。今 ${lines.length} 行`)
  return lines
}

/** プロンプト（例の値。site の入れ方の節の「例: D:\Vault」と同じ場所） */
export const PROMPT = "D:\\Vault>"

export interface CmdStep {
  /** 打つコマンド */
  cmd: string
  /** 出る行 */
  out: string[]
  /** この後に右の絵を替える番号（CMD_SHOTS の添字）。Jade がファイルを読み直すのを待ってから替える */
  shot?: number
}

/** file はメモのファイルの名前（右の Jade の題名は、拡張子を除いた物）、codePage は chcp の出す字。空白のある名前は、cmd.exe では引用符で囲む */
function steps(file: string, codePage: string): CmdStep[] {
  const lines = memoLines(file)
  const arg = file.includes(" ") ? `"${file}"` : file
  return [
    { cmd: "chcp 65001", out: [codePage] },
    { cmd: `type ${arg}`, out: [lines[0]] },
    ...lines.slice(1).map((line, i) => ({ cmd: `echo ${line}>> ${arg}`, out: [], shot: i + 1 })),
    { cmd: `type ${arg}`, out: lines },
  ]
}
export const CMD_STEPS = steps("作業メモ.md", "現在のコード ページ: 65001")
export const CMD_STEPS_EN = steps("Work log.md", "Active code page: 65001")
