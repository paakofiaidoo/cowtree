import { useState } from "react"
import { SendNote } from "@/components/send-note"
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog"
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { toast } from "@/components/ui/toast"
import { nameOf } from "@/data/agents"
import { act, useHub } from "@/data/hub"
import type { HubState } from "@/data/types"
import { useSend } from "@/state/forms"

/** First name and seat name; the seat name alone when there is no first name. */
const full = (s: HubState, name: string) => (nameOf(s, name) === name ? name : `${nameOf(s, name)} (${name})`)

/** Who is master, on every page. Only the signed-in person reaches this page, so only the person switches. */
export function MasterBar() {
  const s = useHub((x) => x)
  const master = s.agents.find((a) => a.role === "master")
  const active = s.agents.filter((a) => a.status === "active")
  const [pick, setPick] = useState("")
  const { note, sending, say, send } = useSend("role")
  const close = () => {
    say(null)
    setPick("")
  }
  async function give() {
    if (!(await send(() => act("role", { name: pick, role: "master" })))) return
    toast.add({ title: `${full(s, pick)} is the master now.`, type: "success" })
    close()
  }
  return (
    <div data-master className="flex shrink-0 items-center justify-end gap-2 border-b px-4 py-2 md:px-8">
      <span id="master-label" className="text-sm text-muted-foreground">
        Master
      </span>
      <Select value={master?.name ?? ""} onValueChange={(v) => v !== master?.name && setPick(v as string)}>
        <SelectTrigger aria-labelledby="master-label" size="sm" className="max-w-64 min-w-44 bg-card">
          <SelectValue>{master ? full(s, master.name) : "Nobody"}</SelectValue>
        </SelectTrigger>
        <SelectContent alignItemWithTrigger={false} align="end" className="max-h-80 w-64">
          <SelectGroup>
            {active.map((a) => (
              <SelectItem key={a.name} value={a.name}>
                {full(s, a.name)}
              </SelectItem>
            ))}
          </SelectGroup>
        </SelectContent>
      </Select>
      <AlertDialog open={!!pick} onOpenChange={(on) => !on && close()}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Switch the master to {pick && full(s, pick)}?</AlertDialogTitle>
            <AlertDialogDescription>{master ? `${full(s, master.name)} becomes an agent.` : "There is no master now."}</AlertDialogDescription>
          </AlertDialogHeader>
          <SendNote note={note} />
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction disabled={sending} onClick={() => void give()}>
              Yes
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  )
}
