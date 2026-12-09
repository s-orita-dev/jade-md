// 上のメニュー（ページの中の節へ飛ぶリンク）。shadcn/ui の NavigationMenu で組む。
// Astro は、.astro に並べた React の部品を 1 つずつ別に描くので、Root と Link を .astro に並べると、Link が Root の中にいることを知らない
// （Base UI の error #41）。そのため、メニューは丸ごと 1 つの部品にする。ブラウザーでは動かさない（HTML に書き出すだけ）
import {
  NavigationMenu,
  NavigationMenuItem,
  NavigationMenuLink,
  NavigationMenuList,
} from "@/components/ui/navigation-menu"

export default function SiteNav({ items }: { items: { href: string; label: string }[] }) {
  return (
    <NavigationMenu aria-label="ページの中" className="links">
      <NavigationMenuList>
        {items.map((n) => (
          <NavigationMenuItem key={n.href}>
            <NavigationMenuLink href={n.href}>{n.label}</NavigationMenuLink>
          </NavigationMenuItem>
        ))}
      </NavigationMenuList>
    </NavigationMenu>
  )
}
