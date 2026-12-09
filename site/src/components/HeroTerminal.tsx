// 最初の 1 画面の PowerShell の窓（元の文字）。Get-Content で、サンプルの Vault のメモ（infra/runbook/DB のバックアップ手順.md）を出す。
// 出す行は、ファイルから読んだ物（index.astro が src/data/vault.ts で読んで、文字のまま渡す）。字を手で写さない。
// 画面の大きさで、出す行の数を変える（広くて背の高い画面: 19 行、積んだとき・背の低い画面: 11 行、スマホ: 6 行。
// 「-Head」の数も、それに合わせて替える。site/design/b.html 128〜130・262〜266・373〜375 行）
import { Fragment } from "react"
import { AnimatedSpan, Terminal, TypingAnimation, type Token } from "@/components/ui/terminal"
import { units as split, type Unit } from "@/lib/source-lines"

const PROMPT = "PS D:\\Vault\\infra\\runbook> "
// コマンド。ファイルの名前は途中で折らない（.st）。「-Head 数」は 1 つの語として折る（.nb）
const COMMAND: Token[] = [
  { text: "Get-Content", className: "cm" },
  { text: " " },
  { text: "'DB のバックアップ手順.md'", className: "st" },
  { text: " " },
  {
    className: "nb",
    tokens: [
      { text: "-Head", className: "pm" },
      { text: " " },
      { text: "19", className: "hn n19" },
      { text: "11", className: "hn n11" },
      { text: "6", className: "hn n6" },
    ],
  },
]
// 行の番号ごとの、隠す印（a: スマホで隠す 7 行目から、b: 積んだとき・背の低い画面で隠す 12 行目から）
const lineClass = (n: number) => (n >= 12 ? "a b" : n >= 7 ? "a" : undefined)

// 行のかたまりを描く。端末の窓は色を付けないので、折らない語（.nb）だけを分ける
function draw(units: Unit[]) {
  return units.map((u, i) => {
    const text = u.pieces.map((p) => p.text).join("")
    return u.nb ? (
      <span key={i} className="nb">
        {text}
      </span>
    ) : (
      <Fragment key={i}>{text}</Fragment>
    )
  })
}

export default function HeroTerminal({ lines, label }: { lines: string[]; label: string }) {
  if (lines.length !== 19) throw new Error(`端末の窓に出す行は 19 行（今 ${lines.length} 行）`)
  return (
    <Terminal
      label={label}
      command={
        <span className="ln0">
          {PROMPT}
          <TypingAnimation tokens={COMMAND} />
        </span>
      }
    >
      {lines.map((line, i) => (
        <AnimatedSpan key={i} className={lineClass(i + 1)}>
          {draw(split(line, false))}
        </AnimatedSpan>
      ))}
      <AnimatedSpan>
        {PROMPT}
        <span className="cur" />
      </AnimatedSpan>
    </Terminal>
  )
}
