import { cn } from "cn"

// キーの札。shadcn/ui の Kbd を、C 案の札（site/design/c.html 75 行）に替えた: --chip の地、--line2 の 1px の縁、角 4px、
// Barlow の 600 で 13px、字の間を少し空ける。影は付けない（DESIGN.md 3 章）。
// 文の中の札を選んでコピーできるように、shadcn/ui の既定の select-none・pointer-events-none は外した。
// 2 行に分かれた文の中で、上下の札が近づきすぎないか（6px 未満）は、site/design/tools/shots.mjs の確かめ（札が上下の行で近い）が見る
function Kbd({ className, ...props }: React.ComponentProps<"kbd">) {
  return (
    <kbd
      data-slot="kbd"
      className={cn(
        "inline-block rounded-sm border border-line2 bg-chip px-[7px] pt-[2px] pb-[3px] font-num text-[13px] leading-[1.2] font-semibold tracking-[.02em] whitespace-nowrap text-strong",
        className
      )}
      {...props}
    />
  )
}

export { Kbd }
