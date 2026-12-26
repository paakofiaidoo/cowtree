import { useMemo } from "react"
import { SendNote } from "@/components/send-note"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardFooter, CardHeader, CardTitle } from "@/components/ui/card"
import { useHub } from "@/data/hub"
import { actPull, forALead, pullName } from "@/data/pulls"
import type { Queued } from "@/data/types"
import { useSend } from "@/state/forms"

/** Pull requests that wait for the person, with the button here too. */
export function HeldMerges() {
  const queue = useHub((s) => s.queue)
  const held = useMemo(() => queue?.filter((q) => q.state === "hold" && !forALead(q)) ?? [], [queue])
  return held.map((q) => <Held key={pullName(q)} q={q} />)
}

function Held({ q }: { q: Queued }) {
  const { note, sending, send } = useSend("held:" + pullName(q))
  return (
    <Card size="sm" data-held={pullName(q)} className="shrink-0">
      <CardHeader>
        <CardTitle>
          <a href={q.url} target="_blank" rel="noopener noreferrer" className="underline-offset-3 hover:underline">
            {q.title}
          </a>
        </CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-1 text-sm">
        <p className="text-muted-foreground">
          Waits for your yes: {q.hold}. {pullName(q)}
        </p>
        <p className="wrap-anywhere">{q.read ? `Read by ${q.read}` : "Not read by a seat."}</p>
        <SendNote note={note} />
      </CardContent>
      <CardFooter>
        <Button size="sm" disabled={sending} aria-label={`Yes, merge ${pullName(q)}`} onClick={() => void send(() => actPull(q, "yes"))}>
          Yes, merge it
        </Button>
      </CardFooter>
    </Card>
  )
}
