import { useEffect, useState } from "react"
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
import { Spinner } from "@/components/ui/spinner"
import { toast } from "@/components/ui/toast"
import { actPull, pullName } from "@/data/pulls"
import { useSend } from "@/state/forms"
import { view, type PullAsk } from "@/state/view"

const TEXT = {
  merge: { title: "Merge this pull request?", text: "The code goes into main now. This starts the build and the release.", go: "Merge", done: "is merged." },
  close: { title: "Close this pull request?", text: "The code does not go in. The branch stays, so it can be opened again on GitHub.", go: "Close it", done: "is closed." },
  queue: { title: "Add this pull request to the queue?", text: "It gets the newest main, waits for green checks, then merges by itself.", go: "Add to queue", done: "is in the queue." },
  fix: { title: "Let an agent fix the conflict?", text: "It goes on the Work page as an order. An agent brings in the newest main, keeps both changes, tests and pushes.", go: "Fix the conflict", done: "goes to an agent." },
}

export function PullDialog() {
  const ask = view.use((v) => v.pullAsk)
  // The words stay while the dialog fades out.
  const [shown, setShown] = useState<PullAsk | null>(null)
  useEffect(() => {
    if (ask) setShown(ask)
  }, [ask])
  const { note, sending, say, send } = useSend("pull")
  const close = () => {
    say(null)
    view.set({ pullAsk: null })
  }
  const it = ask ?? shown
  if (!it) return null
  const { what, pull } = it
  const t = TEXT[what]
  async function go() {
    if (!(await send(() => actPull(pull, what)))) return
    toast.add({ title: `${pullName(pull)} ${t.done}`, type: "success" })
    close()
  }
  return (
    <AlertDialog open={!!ask} onOpenChange={(on) => !on && close()}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{t.title}</AlertDialogTitle>
          <AlertDialogDescription>{t.text}</AlertDialogDescription>
        </AlertDialogHeader>
        <div className="rounded-lg bg-muted px-4 py-3">
          <p className="text-sm text-muted-foreground">{pullName(pull)}</p>
          <p className="font-semibold wrap-anywhere">{pull.title}</p>
          {pull.base && (
            <p className="text-sm wrap-anywhere">
              From <span className="font-mono text-xs">{pull.branch}</span> into <span className="font-mono text-xs">{pull.base}</span>
            </p>
          )}
        </div>
        <SendNote note={note} />
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <AlertDialogAction variant={what === "close" ? "destructive" : "default"} disabled={sending} onClick={() => void go()}>
            {sending && <Spinner data-icon="inline-start" />}
            {t.go}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
