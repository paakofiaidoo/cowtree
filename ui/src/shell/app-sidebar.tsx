import { cn } from "cn"
import { MoonIcon } from "lucide-react"
import { Logo } from "@/components/logo"
import { Badge } from "@/components/ui/badge"
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  useSidebar,
} from "@/components/ui/sidebar"
import { live } from "@/data/hub"
import { toggleTheme } from "@/state/theme"
import { openPage, type Page } from "@/state/view"
import { useNavItem } from "./nav"

const MAIN: Page[] = ["home", "chat", "you", "work", "prs", "prog", "mocks", "agents"]
const LOW: Page[] = ["memory", "add"]

export function AppSidebar() {
  return (
    <Sidebar collapsible="icon" className="border-0!">
      <SidebarHeader className="px-4 pt-5 pb-4">
        <div className="flex items-center gap-3 overflow-hidden">
          <Logo className="size-8 shrink-0" />
          <span className="text-lg font-bold tracking-tight text-sidebar-accent-foreground group-data-[collapsible=icon]:hidden">cowtree</span>
        </div>
      </SidebarHeader>
      <SidebarContent>
        <nav aria-label="Pages">
          <SidebarGroup className="px-3">
            <SidebarMenu className="gap-0.5">
              {MAIN.map((page) => (
                <NavItem key={page} page={page} />
              ))}
            </SidebarMenu>
          </SidebarGroup>
        </nav>
      </SidebarContent>
      <SidebarFooter className="px-3 pb-4">
        <SidebarMenu className="gap-0.5">
          {LOW.map((page) => (
            <NavItem key={page} page={page} />
          ))}
          <SidebarMenuItem>
            <SidebarMenuButton tooltip="Light or dark" onClick={toggleTheme}>
              <MoonIcon />
              <span>Light or dark</span>
            </SidebarMenuButton>
          </SidebarMenuItem>
        </SidebarMenu>
        <LiveSign />
      </SidebarFooter>
    </Sidebar>
  )
}

function NavItem({ page }: { page: Page }) {
  const { active, count, label, name, Icon, tone } = useNavItem(page)
  const { setOpenMobile } = useSidebar()
  return (
    <SidebarMenuItem>
      <SidebarMenuButton
        isActive={active}
        tooltip={name}
        aria-label={label}
        aria-current={active ? "page" : undefined}
        onClick={() => {
          openPage(page)
          setOpenMobile(false)
        }}
      >
        <Icon />
        <span>{name}</span>
        {count > 0 && (
          <Badge variant={tone} className="ml-auto h-5 min-w-5 px-1.5 group-data-[collapsible=icon]:absolute group-data-[collapsible=icon]:-top-0.5 group-data-[collapsible=icon]:right-0">
            {count}
          </Badge>
        )}
      </SidebarMenuButton>
    </SidebarMenuItem>
  )
}

function LiveSign() {
  const on = live.use((l) => l.connected)
  return (
    <div role="status" className="flex h-8 items-center gap-3 px-4 text-xs text-sidebar-foreground">
      <span className={cn("size-2 shrink-0 rounded-full", on ? "bg-online" : "bg-blocked")} />
      <span className="group-data-[collapsible=icon]:sr-only">{on ? "Live" : "Not connected"}</span>
    </div>
  )
}
