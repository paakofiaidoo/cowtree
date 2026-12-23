import { SendNote } from "@/components/send-note"
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { act, useHub } from "@/data/hub"
import { plural } from "@/lib/text"
import { useSend } from "@/state/forms"

const after = (h: number) => (!h ? "Never" : h % 24 ? `After ${h} hours` : `After ${plural(h / 24, "day")}`)

export function IdleSelect() {
  const idle = useHub((s) => s.idle)
  const { note, sending, send } = useSend("idle")
  const choices = [...new Set([0, 6, 24, 72, 168, idle])].sort((a, b) => a - b)
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
      <label htmlFor="idle">Delete free and silent agents</label>
      <Select value={String(idle)} disabled={sending} onValueChange={(v) => void send(() => act("idle", { hours: Number(v) }), "Saved.")}>
        <SelectTrigger id="idle" className="min-w-36 bg-card">
          <SelectValue>{after(idle)}</SelectValue>
        </SelectTrigger>
        <SelectContent alignItemWithTrigger={false}>
          <SelectGroup>
            {choices.map((h) => (
              <SelectItem key={h} value={String(h)}>
                {after(h)}
              </SelectItem>
            ))}
          </SelectGroup>
        </SelectContent>
      </Select>
      {idle > 0 && <span className="text-muted-foreground">With open work: {after(idle * 3).toLowerCase()}</span>}
      <SendNote note={note} />
    </div>
  )
}
