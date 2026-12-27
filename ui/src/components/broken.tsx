import { Component, type ReactNode } from "react"
import { Button } from "@/components/ui/button"
import { Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty"
import { keepAndReload } from "@/state/reload"

/** One broken part shows a message in its own place, and the rest of the page works on. */
export class Broken extends Component<{ children: ReactNode; onBack?: () => void }, { error: Error | null }> {
  state = { error: null as Error | null }
  static getDerivedStateFromError(error: Error) {
    return { error }
  }
  render() {
    const { error } = this.state
    if (!error) return this.props.children
    const back = this.props.onBack
    return (
      <Empty role="alert" className="min-h-60">
        <EmptyHeader>
          <EmptyTitle>This part did not open</EmptyTitle>
          <EmptyDescription className="break-words">{error.message}</EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
          <Button onClick={() => keepAndReload()}>Reload</Button>
          {back && (
            <Button
              variant="outline"
              onClick={() => {
                back()
                this.setState({ error: null })
              }}
            >
              Go back
            </Button>
          )}
        </EmptyContent>
      </Empty>
    )
  }
}
