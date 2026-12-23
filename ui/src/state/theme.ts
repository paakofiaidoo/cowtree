import { saved } from "@/data/store"

const root = document.documentElement
export function startTheme() {
  const wanted = saved.get("theme") || (matchMedia("(prefers-color-scheme:dark)").matches ? "dark" : "light")
  root.classList.toggle("dark", wanted === "dark")
}
export function toggleTheme() {
  saved.set("theme", root.classList.toggle("dark") ? "dark" : "light")
}
