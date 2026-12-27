import {
  BellIcon,
  BookmarkIcon,
  ChartNoAxesColumnIcon,
  GitPullRequestIcon,
  FlaskConicalIcon,
  LayoutDashboardIcon,
  MessageCircleIcon,
  MonitorIcon,
  PenToolIcon,
  SquareKanbanIcon,
  UserRoundPlusIcon,
  UsersRoundIcon,
  type LucideIcon,
} from "lucide-react"
import { useHub } from "@/data/hub"
import { fresh, needs } from "@/data/agents"
import { PAGES, view, type Page } from "@/state/view"

export const ICONS: Record<Page, LucideIcon> = {
  home: LayoutDashboardIcon,
  chat: MessageCircleIcon,
  you: BellIcon,
  work: SquareKanbanIcon,
  prs: GitPullRequestIcon,
  tests: FlaskConicalIcon,
  prog: ChartNoAxesColumnIcon,
  mocks: MonitorIcon,
  design: PenToolIcon,
  agents: UsersRoundIcon,
  memory: BookmarkIcon,
  add: UserRoundPlusIcon,
}

export function useNavItem(page: Page) {
  const active = view.use((v) => v.page === page)
  const readTo = view.use((v) => v.readTo)
  const count = useHub((s) => (page === "you" ? needs(s).length : page === "chat" ? fresh(s, readTo).length : 0))
  const label = PAGES[page] + (count ? `, ${count} ${page === "you" ? "wait" : "new"}` : "")
  return { active, count, label, name: PAGES[page], Icon: ICONS[page], tone: page === "you" ? ("wait" as const) : ("fresh" as const) }
}
