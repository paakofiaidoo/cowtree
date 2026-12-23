import { useState, type FormEvent } from "react"
import { Logo } from "@/components/logo"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Field, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field"
import { InputOTP, InputOTPGroup, InputOTPSlot } from "@/components/ui/input-otp"
import { Spinner } from "@/components/ui/spinner"
import { signIn } from "@/data/hub"

const MAX = 12
const focusPin = () => document.getElementById("pin")?.focus()

export function Gate({ first }: { first: boolean }) {
  const [pin, setPin] = useState("")
  const [error, setError] = useState("")
  const [busy, setBusy] = useState(false)

  async function submit(e: FormEvent) {
    e.preventDefault()
    if (busy) return
    if (!/^\d{4,12}$/.test(pin)) {
      setError("The PIN has 4 to 12 digits.")
      return focusPin()
    }
    setBusy(true)
    setError("")
    try {
      await signIn(pin)
    } catch (x) {
      setError(x instanceof Error ? x.message : "It did not work. Try again.")
      setBusy(false)
      requestAnimationFrame(focusPin)
    }
  }

  // The PIN has no fixed length: one free place more than the digits that are typed.
  const places = Math.min(MAX, Math.max(4, pin.length + (pin.length >= 4 ? 1 : 0)))
  return (
    <main className="grid h-full place-items-center overflow-auto bg-sidebar p-4">
      <Card className="w-full max-w-md border-0">
        <CardHeader>
          <Logo className="mb-3 size-11" />
          <CardTitle className="text-2xl font-bold tracking-tight">
            <h1>cowtree</h1>
          </CardTitle>
          <CardDescription>
            {first
              ? "Choose a PIN of 4 to 12 digits. Only you should know it: with it you answer the agents as yourself. You type it once in each browser."
              : "Type your PIN to read and answer."}
          </CardDescription>
        </CardHeader>
        <CardContent>
          <form noValidate onSubmit={submit}>
            <FieldGroup>
              <Field data-invalid={!!error || undefined}>
                <FieldLabel htmlFor="pin">PIN</FieldLabel>
                <InputOTP
                  id="pin"
                  maxLength={MAX}
                  value={pin}
                  onChange={setPin}
                  pattern="^\d*$"
                  inputMode="numeric"
                  autoComplete="off"
                  autoFocus
                  disabled={busy}
                  aria-invalid={!!error}
                  aria-describedby={error ? "pin-error" : undefined}
                  data-1p-ignore
                >
                  <InputOTPGroup className="flex-wrap gap-1.5">
                    {Array.from({ length: places }, (_, i) => (
                      <InputOTPSlot key={i} index={i} aria-invalid={!!error} className="size-11 rounded-lg border text-xl" />
                    ))}
                  </InputOTPGroup>
                </InputOTP>
                {error && <FieldError id="pin-error">{error}</FieldError>}
              </Field>
              <Button type="submit" id="sign-go" size="lg" disabled={busy}>
                {busy && <Spinner data-icon="inline-start" />}
                Open the chat
              </Button>
            </FieldGroup>
          </form>
        </CardContent>
      </Card>
    </main>
  )
}
