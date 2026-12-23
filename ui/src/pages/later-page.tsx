import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty"
import { ICONS } from "@/shell/nav"
import { PAGES, view, type Page } from "@/state/view"

const PARTS: Partial<Record<Page, string>> = {
  prog: "Done, testing, in progress, blocked and to do for each product, and the test runs.",
  mocks: "All mocks, with the big view for phone, tablet and full width, and your answer.",
  memory: "How things stand, rules and decisions, what agents learned, files held by an agent, commands in the shared terminal.",
  add: "Name, tool and lead, then the text to paste into the new agent.",
}

/** Holds the place of a page that is built after the look is approved. */
export function LaterPage() {
  const page = view.use((v) => v.page)
  const Icon = ICONS[page]
  return (
    <Empty>
      <EmptyHeader>
        <EmptyMedia variant="icon">
          <Icon />
        </EmptyMedia>
        <EmptyTitle>{PAGES[page]}</EmptyTitle>
        <EmptyDescription>{PARTS[page]} It stays, and gets this look after your yes.</EmptyDescription>
      </EmptyHeader>
    </Empty>
  )
}
