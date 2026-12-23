import { Alert, AlertDescription } from "@/components/ui/alert"
import { nameOf } from "@/data/agents"
import { useHub } from "@/data/hub"

export function SwitchNotice() {
  const text = useHub((s) => {
    const { pings, offer } = s.switch
    if (!pings) return ""
    if (offer) return `The master does not answer. The role is offered to ${offer === "all" ? "all agents" : nameOf(s, offer)}.`
    return `The master is silent. Ping ${pings} of 5.`
  })
  if (!text) return null
  return (
    <Alert className="border-wait-line bg-wait-soft">
      <AlertDescription className="text-foreground">{text}</AlertDescription>
    </Alert>
  )
}
