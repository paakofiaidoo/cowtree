import { cn } from "cn"
import { useHub } from "@/data/hub"
import { firstLine, nameOf } from "@/data/agents"
import type { HubState, Message } from "@/data/types"

/** Where an answer to a message goes: its channel, else the agent in it. */
export function answerRoom(m: Message) {
  if (m.recipient.startsWith("#")) return m.recipient
  return m.sender === "user" ? m.recipient : m.sender
}

const wordsOf = (s: HubState, id: number, n: number) => {
  const m = s.messages.find((x) => x.id === id)
  return m ? `${nameOf(s, m.sender)}: ${firstLine(s, m, n)}` : ""
}

/** The message that is answered: its number, who wrote it and its first words. */
export function Quote({ id, className }: { id: number; className?: string }) {
  const words = useHub((s) => wordsOf(s, id, 110))
  return (
    <p data-quote={id} className={cn("text-xs wrap-anywhere", className)}>
      <b className="font-semibold tabular-nums">#{id}</b> {words || "An older message"}
    </p>
  )
}
