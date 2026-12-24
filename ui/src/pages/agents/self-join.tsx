import { SendNote } from "@/components/send-note"
import { Button } from "@/components/ui/button"
import { Switch } from "@/components/ui/switch"
import { act, useHub } from "@/data/hub"
import { useSend } from "@/state/forms"

export function SelfJoin() {
  const on = useHub((s) => !s.self_join_off)
  const { note, sending, send } = useSend("selfjoin")
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
      <Switch id="self-join" checked={on} disabled={sending} onCheckedChange={(v) => void send(() => act("selfjoin", { on: v }), "Saved.")} />
      <label htmlFor="self-join">New agents join by themselves</label>
      <SendNote note={note} />
    </div>
  )
}

/** An agent that joined without a code cannot become the master or save orders until somebody confirms it. */
export function Confirm({ name }: { name: string }) {
  const { note, sending, send } = useSend("confirm:" + name)
  return (
    <div className="flex flex-wrap items-center gap-2 pt-1 text-sm">
      Joined by itself
      <Button size="xs" variant="outline" disabled={sending} onClick={() => void send(() => act("confirm", { name }), "Confirmed.")}>
        Confirm
      </Button>
      <SendNote note={note} />
    </div>
  )
}
