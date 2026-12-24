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
import { SendNote } from "@/components/send-note"
import { api } from "@/data/api"
import { useSend } from "@/state/forms"

export function LogOut({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const { note, sending, send } = useSend("out")
  async function go() {
    if (await send(() => api.act("out", {}))) location.reload()
  }
  return (
    <AlertDialog open={open} onOpenChange={onOpenChange}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Log out of this browser?</AlertDialogTitle>
          <AlertDialogDescription>You need your PIN again to open the page. The agents go on.</AlertDialogDescription>
        </AlertDialogHeader>
        <SendNote note={note} />
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <AlertDialogAction disabled={sending} onClick={() => void go()}>
            Log out
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
