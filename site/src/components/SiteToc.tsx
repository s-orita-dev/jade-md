// 幅の狭い画面の目次（下絵 C の .toc。site/design/c.html 299〜304 行・365〜370 行）。shadcn/ui の Collapsible で組む（DESIGN.md 5 章の表）。
// 押すと、全部の章へのリンクが出る。章を選んだら閉じる。幅の広い画面では、page.css が隠す（上の帯のメニューを出す）
import { useState } from "react"
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"

export default function SiteToc({ items }: { items: { href: string; label: string }[] }) {
  const [open, setOpen] = useState(false)
  return (
    <Collapsible className="toc" open={open} onOpenChange={setOpen}>
      <CollapsibleTrigger className="toc-btn">目次</CollapsibleTrigger>
      <CollapsibleContent render={<nav aria-label="目次" />}>
        {items.map((n) => (
          <a key={n.href} href={n.href} onClick={() => setOpen(false)}>
            {n.label}
          </a>
        ))}
      </CollapsibleContent>
    </Collapsible>
  )
}
