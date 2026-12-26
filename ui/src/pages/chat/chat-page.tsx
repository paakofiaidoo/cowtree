import { useEffect, useState } from "react"
import { cn } from "cn"
import { Sheet, SheetContent, SheetHeader, SheetTitle } from "@/components/ui/sheet"
import { hub, useHub } from "@/data/hub"
import { needs } from "@/data/agents"
import { roomOf, view } from "@/state/view"
import { AllChats } from "./all-chats"
import { ChatList } from "./chat-list"
import { Details } from "./details"
import { Found } from "./found"
import { Room } from "./room"

export function ChatPage() {
  const page = view.use((v) => v.page)
  const show = view.use((v) => v.show)
  const hits = view.use((v) => v.hits)
  const wanted = view.use((v) => v.room)
  const found = useHub(() => roomOf(wanted))
  const room = wanted === "*" ? "*" : found
  const [details, setDetails] = useState(false)

  useEffect(() => {
    const first = needs(hub())
    if (page === "you" && first.length && !first.some((n) => n.agent === view.get().room)) view.set({ room: first[0].agent })
  }, [page])

  return (
    <div className="flex min-h-0 flex-1">
      <ChatList className={cn("w-full md:flex md:w-80 md:shrink-0 md:border-r xl:w-88", show === "room" && "hidden")} current={hits ? "" : room} />
      <div className={cn("min-h-0 min-w-0 flex-1 md:flex", show === "room" ? "flex" : "hidden")}>
        {hits ? <Found hits={hits} /> : room === "*" ? <AllChats /> : <Room key={room} room={room} onDetails={() => setDetails(true)} />}
      </div>
      {room !== "*" && <aside aria-label={room === "all" ? "Who is here" : "About this agent"} className="hidden w-76 shrink-0 overflow-y-auto border-l bg-card scrollbar-thin xl:block">
        <Details room={room} />
      </aside>}
      <Sheet open={details} onOpenChange={setDetails}>
        <SheetContent className="gap-0 overflow-y-auto">
          <SheetHeader className="sr-only">
            <SheetTitle>Details</SheetTitle>
          </SheetHeader>
          <Details room={room} onLeave={() => setDetails(false)} />
        </SheetContent>
      </Sheet>
    </div>
  )
}
