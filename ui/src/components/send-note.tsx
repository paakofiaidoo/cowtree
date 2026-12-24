import { cn } from "cn"
import { FieldError } from "@/components/ui/field"

export function SendNote({ note, className }: { note?: { ok: boolean; text: string }; className?: string }) {
  if (!note) return null
  if (!note.ok) return <FieldError className={className}>{note.text}</FieldError>
  return (
    <p role="status" className={cn("text-sm font-medium text-primary dark:text-foreground", className)}>
      {note.text}
    </p>
  )
}
