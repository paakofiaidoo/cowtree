import {
  BellIcon,
  BookmarkIcon,
  ChartNoAxesColumnIcon,
  GitPullRequestIcon,
  FlaskConicalIcon,
  LayoutDashboardIcon,
  MessageCircleIcon,
  PenToolIcon,
  SquareTerminalIcon,
  SquareKanbanIcon,
  UserRoundPlusIcon,
  UsersRoundIcon,
  type LucideIcon,
} from "lucide-react"
import { useHub } from "@/data/hub"
import { freshIn, needs } from "@/data/agents"
import { PAGES, view, type Page } from "@/state/view"

export const ICONS: Record<Page, LucideIcon> = {
  home: LayoutDashboardIcon,
  chat: MessageCircleIcon,
  you: BellIcon,
  work: SquareKanbanIcon,
  prs: GitPullRequestIcon,
  tests: FlaskConicalIcon,
  prog: ChartNoAxesColumnIcon,
  design: PenToolIcon,
  agents: UsersRoundIcon,
  terms: SquareTerminalIcon,
  memory: BookmarkIcon,
  add: UserRoundPlusIcon,
}

export function useNavItem(page: Page) {
  const active = view.use((v) => v.page === page || (page === "agents" && v.page === "terms"))
  const readTo = view.use((v) => v.readTo)
  const project = view.use((v) => v.project)
  const count = useHub((s) => (page === "you" ? needs(s).length : page === "chat" ? freshIn(s, readTo, project).length : page === "design" ? s.mocks.filter((m) => m.status === "open").length : 0))
  const label = PAGES[page] + (count ? `, ${count} ${page === "chat" ? "new" : "wait"}` : "")
  return { active, count, label, name: PAGES[page], Icon: ICONS[page], tone: page === "chat" ? ("fresh" as const) : ("wait" as const) }
}
