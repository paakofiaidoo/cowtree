import { memo, useState } from "react"
import { cn } from "cn"
import { Button } from "@/components/ui/button"

const LONG = 520

function linked(text: string) {
  return text.split(/(https?:\/\/[^\s<>"')]+)/).map((part, i) =>
    i % 2 ? (
      <a key={i} href={part} target="_blank" rel="noopener noreferrer" className="underline underline-offset-3">
        {part}
      </a>
    ) : (
      part
    ),
  )
}

/** Text of an agent. It is only ever shown as text; http and https addresses become links. */
export const RichText = memo(function RichText({ text, className }: { text: string; className?: string }) {
  const [open, setOpen] = useState(false)
  const long = text.length > LONG
  const shown = long && !open ? text.slice(0, 420).replace(/\s+\S*$/, "") + "\u2026" : text
  return (
    <div className={cn("wrap-anywhere whitespace-pre-wrap", className)}>
      {linked(shown)}
      {long && (
        <Button variant="link" className="block h-auto p-0 pt-1 text-current underline" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? "Show less" : "Read all"}
        </Button>
      )}
    </div>
  )
})
