import { AgentName } from "@/components/face"
import { Ago } from "@/components/time"
import { Badge } from "@/components/ui/badge"
import { useHub } from "@/data/hub"
import { cut } from "@/lib/text"

export function AnsweredList() {
  const list = useHub((s) => s.answered)
  if (!list.length) return null
  return (
    <details className="mt-3 border-t px-3 pt-3">
      <summary className="cursor-pointer py-1 text-sm text-muted-foreground">What you said yes or no to</summary>
      <ul className="flex flex-col gap-3 pt-2">
        {list.map((r) => (
          <li key={r.id} className="text-sm">
            <span className="flex items-center gap-2">
              <Badge variant={r.status === "approved" ? "ok" : "destructive"}>{r.status === "approved" ? "Yes" : "No"}</Badge>
              <span className="text-muted-foreground">
                <AgentName name={r.agent} />, <Ago at={r.at} />
              </span>
            </span>
            <p className="pt-1 wrap-anywhere">{cut(r.text, 160)}</p>
          </li>
        ))}
      </ul>
    </details>
  )
}
