import { cn } from "cn"
import { MenuIcon } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { useSidebar } from "@/components/ui/sidebar"
import { openPage, view, type Page } from "@/state/view"
import { useNavItem } from "./nav"

const MAIN: Page[] = ["home", "chat", "you", "work"]
const item = "h-13 flex-1 flex-col gap-0.5 rounded-lg px-1 text-xs font-medium text-muted-foreground [&_svg:not([class*='size-'])]:size-5"

export function BottomBar() {
  const { setOpenMobile, openMobile } = useSidebar()
  const elsewhere = view.use((v) => !MAIN.includes(v.page))
  return (
    <nav aria-label="Main pages" className="fixed inset-x-0 bottom-0 z-20 flex border-t bg-card px-2 py-1 pb-[calc(0.25rem+env(safe-area-inset-bottom))] md:hidden">
      {MAIN.map((page) => (
        <BarItem key={page} page={page} />
      ))}
      <Button variant="ghost" className={cn(item, elsewhere && "text-primary dark:text-foreground")} aria-expanded={openMobile} onClick={() => setOpenMobile(true)}>
        <MenuIcon />
        More
      </Button>
    </nav>
  )
}

function BarItem({ page }: { page: Page }) {
  const { active, count, label, name, Icon, tone } = useNavItem(page)
  return (
    <Button
      variant="ghost"
      aria-label={label}
      aria-current={active ? "page" : undefined}
      className={cn(item, active && "font-bold text-primary dark:text-foreground")}
      onClick={() => openPage(page)}
    >
      <span className="relative">
        <Icon />
        {count > 0 && (
          <Badge variant={tone} className="absolute -top-2 left-3 h-4.5 min-w-4.5 px-1 text-[0.6875rem]">
            {count}
          </Badge>
        )}
      </span>
      {name}
    </Button>
  )
}
