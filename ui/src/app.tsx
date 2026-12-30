import { useEffect, type ComponentType } from "react"
import { SidebarInset, SidebarProvider } from "@/components/ui/sidebar"
import { Broken } from "@/components/broken"
import { Button } from "@/components/ui/button"
import { live, refresh } from "./data/hub"
import { needs } from "./data/agents"
import { Toaster } from "@/components/ui/toast"
import { AgentsPage } from "./pages/agents/agents-page"
import { ChatPage } from "./pages/chat/chat-page"
import { HomePage } from "./pages/home/home-page"
import { AddPage } from "./pages/later/add-page"
import { MemoryPage } from "./pages/later/memory-page"
import { DesignPage, Editor } from "./pages/design/design-page"
import { editing } from "./data/design"
import { ProgressPage } from "./pages/later/progress-page"
import { PullDialog } from "./pages/pulls/pull-dialog"
import { PullsPage } from "./pages/pulls/pulls-page"
import { TerminalsPage } from "./pages/terminals/terminals-page"
import { TestsPage } from "./pages/tests/tests-page"
import { WorkPage } from "./pages/work/work-page"
import { TaskDialog } from "./pages/work/task-dialog"
import { AppSidebar } from "./shell/app-sidebar"
import { BottomBar } from "./shell/bottom-bar"
import { Gate } from "./shell/gate"
import { MasterBar } from "./shell/master-bar"
import { useSidebarOpen } from "./shell/use-sidebar-open"
import { keepAndReload, update } from "./state/reload"
import { markRead, view, type Page } from "./state/view"

const VIEWS: Record<Page, ComponentType> = {
  home: HomePage,
  chat: ChatPage,
  you: ChatPage,
  work: WorkPage,
  prs: PullsPage,
  tests: TestsPage,
  prog: ProgressPage,
  design: DesignPage,
  agents: AgentsPage,
  terms: TerminalsPage,
  memory: MemoryPage,
  add: AddPage,
}

export function App() {
  const gate = live.use((l) => l.gate)
  if (gate === "loading") return null
  return gate === "open" ? <Shell /> : <Gate first={gate === "choose"} />
}

function Shell() {
  const page = view.use((v) => v.page)
  const [open, setOpen] = useSidebarOpen()
  useBackground(page)
  const View = VIEWS[page]
  const file = editing.use((e) => e.file)
  const mock = view.use((v) => v.mock)
  const editor = page === "design" && !mock && !!file
  return (
    <SidebarProvider open={open} onOpenChange={setOpen} className="h-dvh min-h-0">
      <AppSidebar />
      <SidebarInset className="min-h-0 min-w-0 pb-[calc(3.75rem+env(safe-area-inset-bottom))] md:pb-0">
        <MasterBar />
        <Updated />
        {file && <Editor file={file} shown={editor} />}
        {!editor && (
          <Broken key={`${page === "you" ? "chat" : page} ${mock}`} onBack={mock ? () => view.set({ mock: 0 }) : undefined}>
            <View />
          </Broken>
        )}
      </SidebarInset>
      <BottomBar />
      <TaskDialog />
      <PullDialog />
      <Toaster />
    </SidebarProvider>
  )
}

function Updated() {
  const is = update.use((u) => u.is)
  if (!is) return null
  return (
    <div role="status" className="flex flex-wrap items-center gap-2 border-b p-2 text-sm font-medium">
      {is === "now" ? "cowtree was updated. Reloading." : "cowtree was updated. Save your design file, then reload."}
      {is === "ask" && (
        <Button variant="outline" onClick={keepAndReload}>
          Reload
        </Button>
      )}
    </div>
  )
}

function useBackground(page: Page) {
  const state = live.use((l) => l.state)
  useEffect(() => {
    markRead()
    const n = state ? needs(state).length : 0
    document.title = (n ? `(${n}) ` : "") + "cowtree"
  }, [state, page])
  useEffect(() => {
    const ask = () => {
      markRead()
      if (page === "home" || page === "prs") void refresh("pulls")
      if (page === "home" || page === "prog") void refresh("progress")
    }
    ask()
    const timer = setInterval(ask, 15_000)
    document.addEventListener("visibilitychange", ask)
    return () => {
      clearInterval(timer)
      document.removeEventListener("visibilitychange", ask)
    }
  }, [page])
}
