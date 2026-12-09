// ページに出す「元の文字」（PowerShell の窓と、対照表の黒い欄）を、サンプルの Vault（docs/screenshots/vault）の .md から作る。
// 画面の絵（site/public/shots）も同じ Vault で撮っているので、字を手で写さず、ファイルから読んで、1 字も違わないようにする。
// 読むのはビルドの時だけ（Astro の frontmatter から呼ぶ）。ページには、読んだ字が HTML として入る。
// Vite の import.meta.glob で読むので、Astro をどの場所から動かしても同じファイルを読む（dev では、ファイルを直すと描き直す）
const PREFIX = "../../../docs/screenshots/vault/"
const FILES = import.meta.glob<string>("../../../docs/screenshots/vault/**/*.md", {
  query: "?raw",
  import: "default",
  eager: true,
})

/** Vault の中の .md（「/」区切りの場所）を、行の配列で返す（改行は CRLF・LF のどちらでもよい。最後の空行は落とす） */
export function readLines(rel: string): string[] {
  const text = FILES[PREFIX + rel]
  if (text === undefined) throw new Error(`サンプルの Vault（docs/screenshots/vault）に無い: ${rel}`)
  const lines = text.split(/\r?\n/)
  if (lines.at(-1) === "") lines.pop()
  return lines
}
