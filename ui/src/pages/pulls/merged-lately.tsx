import { Ago } from "@/components/time"
import { cn } from "cn"
import { nameOf } from "@/data/agents"
import { useHub } from "@/data/hub"
import { pullName } from "@/data/pulls"
import type { Pull } from "@/data/types"

const DEPLOY: Record<string, string> = { SUCCESS: "deploy green", FAILURE: "deploy failed", ERROR: "deploy failed", PENDING: "deploy runs", EXPECTED: "deploy runs" }

/** Every merge GitHub knows of, also those made by hand or with GitHub's own button. */
export function MergedLately({ list }: { list: Pull[] }) {
  const s = useHub((x) => x)
  const latest = [...list].sort((a, b) => b.at.localeCompare(a.at)).slice(0, 12)
  return (
    <section aria-labelledby="merged-lately" className="flex flex-col gap-2">
      <h2 id="merged-lately" className="text-lg font-bold">
        Merged lately
      </h2>
      {!latest.length && <p className="text-sm text-muted-foreground">Nothing was merged yet.</p>}
      <ul className="flex flex-col">
        {latest.map((p) => {
          const by = s.merged_by?.[p.url]
          const who = !by ? "outside the queue" : by.agent === "user" ? "by you" : `added by ${nameOf(s, by.agent)}`
          const deploy = by?.deploy || DEPLOY[p.deploy ?? ""] || "no deploy run"
          return (
            <li key={p.url} data-merged={pullName(p)} className="flex flex-col gap-0.5 border-b py-2.5 last:border-0">
              <a href={p.url} target="_blank" rel="noopener noreferrer" className="line-clamp-2 text-sm font-semibold underline-offset-3 hover:underline">
                {p.title}
              </a>
              <p className="text-sm text-muted-foreground">
                {pullName(p)} · <Ago at={Date.parse(p.at) / 1000} />
              </p>
              <p className="text-sm text-muted-foreground">
                {who} · <span className={cn(/fail/i.test(deploy) && "font-medium text-destructive")}>{deploy}</span>
              </p>
            </li>
          )
        })}
      </ul>
    </section>
  )
}
