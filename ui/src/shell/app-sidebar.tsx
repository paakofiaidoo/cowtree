import { ChangeLog } from "@/components/change-log"
import { cn } from "cn"
import { useState } from "react"
import { LogOutIcon, MoonIcon, type LucideIcon } from "lucide-react"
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
import { Button } from "@/components/ui/button"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { live } from "@/data/hub"
import { toggleTheme } from "@/state/theme"
import { openPage, type Page } from "@/state/view"
import { LogOut } from "./log-out"
import { useNavItem } from "./nav"

const MAIN: Page[] = ["home", "chat", "you", "work", "prs", "tests", "prog", "mocks", "design", "agents"]
const LOW: Page[] = ["memory", "add"]

export function AppSidebar() {
  const [leaving, setLeaving] = useState(false)
  return (
    <Sidebar collapsible="icon" className="border-0!">
      <SidebarHeader className="px-4 pt-5 pb-4">
        <div className="-m-1 flex items-center gap-3 overflow-hidden p-1">
          <LiveLogo />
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
      <SidebarFooter className="gap-2 px-3 pb-4">
        <div className="flex justify-between group-data-[collapsible=icon]:flex-col group-data-[collapsible=icon]:items-center">
          {LOW.map((page) => (
            <LowItem key={page} page={page} />
          ))}
          <IconItem name="Light or dark" Icon={MoonIcon} onClick={toggleTheme} />
          <IconItem name="Log out" Icon={LogOutIcon} onClick={() => setLeaving(true)} />
        </div>
        <Version />
        <LogOut open={leaving} onOpenChange={setLeaving} />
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

function LowItem({ page }: { page: Page }) {
  const { active, name, Icon } = useNavItem(page)
  const { setOpenMobile } = useSidebar()
  return (
    <IconItem
      name={name}
      Icon={Icon}
      active={active}
      onClick={() => {
        openPage(page)
        setOpenMobile(false)
      }}
    />
  )
}

function IconItem({ name, Icon, active, onClick }: { name: string; Icon: LucideIcon; active?: boolean; onClick: () => void }) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="ghost"
            size="icon"
            aria-label={name}
            aria-current={active ? "page" : undefined}
            className={cn("size-10 text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground", active && "bg-sidebar-accent text-sidebar-accent-foreground")}
            onClick={onClick}
          />
        }
      >
        <Icon className="size-4.5" />
      </TooltipTrigger>
      <TooltipContent side="top">{name}</TooltipContent>
    </Tooltip>
  )
}

function Version() {
  const version = live.use((l) => l.state?.version)
  return version ? <ChangeLog version={version} className="self-start px-2.5 text-xs text-sidebar-foreground group-data-[collapsible=icon]:hidden" /> : null
}

function LiveLogo() {
  const on = live.use((l) => l.connected)
  const name = on ? "Live" : "Not connected"
  return (
    <span className="relative shrink-0" title={name}>
      <Logo className="size-8" />
      <span role="status" className={cn("absolute -right-1 -bottom-1 size-3 rounded-full border-2 border-sidebar", on ? "bg-online" : "bg-blocked")}>
        <span className="sr-only">{name}</span>
      </span>
    </span>
  )
}
