// What cowtree takes out of the editor: its own chat and AI, sharing over public relays, and fonts from the web.
import fs from 'node:fs'
const edit = (file, from, to) => {
  const text = fs.readFileSync(file, 'utf8')
  if (!text.includes(from)) throw new Error(`${file} changed: see design/FORK.md`)
  fs.writeFileSync(file, text.replaceAll(from, to))
}
for (const file of ['src/components/PropertiesPanel.vue', 'src/components/MobileDrawer.vue']) edit(file, '<ChatPanel />', '')
const home = 'src/components/home/search/HomeSearchActions.vue'
edit(home, `<HomeJoinRoom compact :size="isTouch ? 'lg' : 'md'" />`, '')
edit(home, `<HomeJoinRoom :size="isTouch ? 'lg' : 'md'" />`, '')
// cowtree brings the agent commands, so the editor looks for no server of its own
edit('src/app/automation/mcp/health.ts', '  try {\n    const headers = authToken', '  if (globalThis.location) return null\n  try {\n    const headers = authToken')
edit('src/app/editor/fonts/index.ts', 'DEFAULT_ONLINE_FONTS = true', 'DEFAULT_ONLINE_FONTS = false')
edit('src/app/editor/fonts/index.ts', "'op-online-fonts-enabled'", "'cowtree-online-fonts'")
edit('packages/core/src/text/font/bundled.ts', "  'Noto Naskh Arabic|Regular':", "  ...Object.fromEntries(INTER_WEIGHTS.map((weight) => [`Outfit|${weight}`, '/Outfit.woff2'])),\n  'Noto Naskh Arabic|Regular':")
fs.appendFileSync('src/app.css', '\n[data-test-id="collab-share-button"], [data-test-id="properties-tab-ai"] { display: none !important; }\n')
