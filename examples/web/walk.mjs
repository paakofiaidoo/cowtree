#!/usr/bin/env node
// Opens every page it can reach from the first one, and takes a picture of each.
//   node walk.mjs            both sizes
//   node walk.mjs desktop    one size: desktop or phone
// Set BASE_URL to your site. Needs: npm i -D playwright && npx playwright install chromium
import { mkdirSync, writeFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"
import { chromium } from "playwright"

const BASE = new URL(process.env.BASE_URL || "http://localhost:3000")
const MAX = Number(process.env.MAX_PAGES || 40)
const SIZES = { desktop: { width: 1440, height: 900 }, phone: { width: 390, height: 844 } }
const only = process.argv[2]
if (only && !SIZES[only]) {
  console.log(`FAIL no part ${only}; parts: ${Object.keys(SIZES).join(", ")}`)
  process.exit(1)
}
const out = join(dirname(fileURLToPath(import.meta.url)), "report")
mkdirSync(out, { recursive: true })
writeFileSync(join(out, ".gitignore"), "*\n")

let passed = 0
let failed = 0
const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME } : {})
for (const size of only ? [only] : Object.keys(SIZES)) {
  const page = await browser.newPage({ viewport: SIZES[size] })
  const errors = []
  page.on("pageerror", (e) => errors.push(e.message))
  const todo = [BASE.href]
  const seen = new Set(todo)
  for (let n = 0; n < todo.length && n < MAX; n++) {
    const url = todo[n]
    errors.length = 0
    const wrong = []
    try {
      const answer = await page.goto(url, { waitUntil: "load", timeout: 20_000 })
      if (answer && answer.status() >= 400) wrong.push(`status ${answer.status()}`)
      if (!(await page.locator("body").innerText()).trim()) wrong.push("the page is empty")
      const wide = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)
      if (wide > 1) wrong.push(`${wide} pixels too wide`)
      for (const href of await page.$$eval("a[href]", (all) => all.map((a) => a.href))) {
        const link = new URL(href)
        link.hash = ""
        // Links that change something, such as log out, are not for a walk.
        if (link.origin === BASE.origin && !seen.has(link.href) && !/log-?out|sign-?out|delete/i.test(link.pathname)) {
          seen.add(link.href)
          todo.push(link.href)
        }
      }
    } catch (e) {
      wrong.push(e.message.split("\n")[0])
    }
    wrong.push(...errors)
    const path = new URL(url).pathname
    const name = `${wrong.length ? "failed-" : ""}${size}-${path.replace(/\W+/g, "-").replace(/^-|-$/g, "") || "home"}.png`
    await page.screenshot({ path: join(out, name) }).catch(() => {})
    if (wrong.length) failed++
    else passed++
    console.log(wrong.length ? `FAIL ${size} ${path}: ${wrong.join("; ")}` : `PASS ${size} ${path}`)
  }
  await page.close()
}
await browser.close()
console.log(`${passed} passed, ${failed} failed`)
process.exit(failed ? 1 : 0)
