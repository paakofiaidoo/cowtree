import { StrictMode } from "react"
import { createRoot } from "react-dom/client"
import { CSPProvider } from "@base-ui/react/csp-provider"
import { TooltipProvider } from "@/components/ui/tooltip"
import { App } from "./app"
import { Broken } from "./components/broken"
import { start } from "./data/hub"
import { startReload } from "./state/reload"
import { startTheme } from "./state/theme"
import "./index.css"

startTheme()
startReload()

// input-otp adds its own style tag, which the page does not allow, unless this id is there already.
document.head.append(Object.assign(document.createElement("meta"), { id: "input-otp-style" }))

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <CSPProvider disableStyleElements>
      <TooltipProvider>
        <Broken>
          <App />
        </Broken>
      </TooltipProvider>
    </CSPProvider>
  </StrictMode>,
)
void start()
