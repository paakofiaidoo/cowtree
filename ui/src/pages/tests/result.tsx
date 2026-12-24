import type { ScriptRun } from "@/data/types"

const WORDS = { waits: "Waits for its turn", runs: "Runs now", passed: "All passed", failed: "Failed", stopped: "Stopped", lost: "Ended without a result" }

export function Result({ run }: { run: ScriptRun | null }) {
  if (!run) return <span>Never run</span>
  const n = run.result
  if (run.state === "passed")
    return (
      <span>
        <span className="font-semibold text-primary dark:text-done">All passed</span>
        {!!n?.passed && `, ${n.passed.toLocaleString("en")}`}
        {!!n?.skipped && `, ${n.skipped} skipped`}
      </span>
    )
  const word = <span className="font-semibold text-destructive">{WORDS[run.state]}</span>
  if (!n || typeof n.passed !== "number") return word
  return (
    <span>
      {run.state !== "failed" && <>{word}: </>}
      {n.passed.toLocaleString("en")} passed, <span className={n.failed ? "font-semibold text-destructive" : ""}>{n.failed} failed</span>, {n.skipped} skipped
    </span>
  )
}
