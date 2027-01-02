import { spawn, execFileSync } from 'node:child_process'
const [chrome, url, dir] = process.argv.slice(2)
const wait = (ms) => new Promise((r) => setTimeout(r, ms))
const p = spawn(chrome, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${dir}`, '--no-first-run', '--window-size=1400,900', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] })
const fail = (why) => { console.error('FAIL', why); p.kill(); process.exit(1) }
setTimeout(() => fail('the page test took more than 90 seconds'), 90000).unref()
const base = await new Promise((ok) => { let s = ''; p.stderr.on('data', (d) => { const m = /ws:\/\/([^/]+)\//.exec((s += d)); if (m) ok(m[1]) }) })
const tab = (await (await fetch(`http://${base}/json/list`)).json()).find((t) => t.type === 'page')
const ws = new WebSocket(tab.webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r))
let id = 0; const open = new Map(), errors = []
ws.onmessage = ({ data }) => {
  const m = JSON.parse(data)
  if (m.id) { open.get(m.id)(m.result ?? m); open.delete(m.id) }
  if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text)
}
const send = (method, params = {}) => new Promise((r) => { open.set(++id, r); ws.send(JSON.stringify({ id, method, params })) })
const js = async (expression) => (await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })).result?.value
const until = async (what, why) => {
  for (let i = 0; i < 80; i++) { if (await js(`!!(${what})`)) return; await wait(100) }
  fail(`${why}. On the page: ${JSON.stringify(await js('document.body.innerText.slice(0, 400)'))} ${errors.join(' | ')}`)
}
const button = (name) => `[...document.querySelectorAll('button, a')].find((b) => (b.getAttribute('aria-label') || b.innerText).trim() === ${JSON.stringify(name)})`
const press = async (name) => { await until(button(name), `no button ${name}`); await js(`${button(name)}.click()`) }
await send('Runtime.enable'); await send('Page.enable')
await send('Page.navigate', { url }); await until("document.querySelector('input')", 'no PIN page')
await js("fetch('/api/pin', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ pin: '4321' }) }).then((r) => r.ok)")
await js("location.hash = 'design'; setTimeout(() => location.reload(), 50); 1"); await wait(500)

const frame = "document.querySelector('iframe[title=\"Preview of the mock\"]')"
for (const name of ['Third', 'Second', 'First']) {
  await press(name); await until(frame, `a click on the title of ${name} does not open it`)
  await press('Design'); await until(button(`Open ${name} big`), 'no way back')
  await press(`Open ${name} big`); await until(frame, `a click on the picture of ${name} does not open it`)
  await press('Design')
}

// a project channel opens as itself, takes a message, and shows the camera of a phone
const typed = (text) => `(() => { const t = document.getElementById('say:#lykafrica'); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(t, ${JSON.stringify(text)}); t.dispatchEvent(new Event('input', { bubbles: true })) })()`
await js("location.hash = 'chat'; 1"); await until("document.querySelector('[data-chat=\"#lykafrica\"]')", 'no project in the chat list')
await js("document.querySelector('[data-chat=\"#lykafrica\"]').click()"); await until("document.querySelector('header h2')?.innerText === 'Lykafrica gateway'", 'a click on a project opens another chat')
await until("document.querySelector('[role=group][aria-label=\"No project yet\"] [data-chat=alice]')", 'a chat without a project is not shown');
await js("fetch('/api/project', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ name: 'alice', project: 'lykafrica' }) }).then(() => 1)");
await until("document.querySelector('[role=group][aria-label=\"Lykafrica gateway\"] [data-chat=alice]')", 'a linked chat is not in its project group'); await until("document.getElementById('say:#lykafrica')", 'no message box in the project channel'); await js(typed('hello project')); await press('Send')
await until("[...document.querySelectorAll('[aria-label=\"Messages\"]')].some((e) => e.innerText.includes('hello project'))", 'a message to a project is not shown there')
// a project shows the chats of its agents, and Everyone shows the project on each
execFileSync(process.env.CT, ['chat', 'send', 'boss', 'from a seat of the project'], { env: { ...process.env, COWTREE_SESSION: 'A' } })
const shown = "[...document.querySelectorAll('[data-from=alice]')].find((e) => e.innerText.includes('from a seat of the project'))"
await until(shown, 'the chat of an agent is not shown in its project')
await js("document.querySelector('[data-chat=all]').click()"); await until(`${shown}?.innerText.includes('Lykafrica gateway')`, 'a message in Everyone has no project')
// a reply shows the message it belongs to, and goes to who wrote it
await js(`[...${shown}.querySelectorAll('button')].find((b) => b.innerText.includes('Reply')).click()`)
await until("document.querySelector('[data-form=say] [data-quote]')?.innerText.includes('from a seat of the project')", 'the message box does not show what is answered')
await js("(() => { const t = document.querySelector('[data-form=say] textarea'); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(t, 'I mean this one'); t.dispatchEvent(new Event('input', { bubbles: true })) })()")
await until("!document.querySelector('[data-form=say] [type=submit]').disabled", 'cannot send the reply'); await js("document.querySelector('[data-form=say] [type=submit]').click()")
await until("[...document.querySelectorAll('[data-from=me]')].some((e) => e.innerText.includes('I mean this one') && e.innerText.includes('to ') && e.querySelector('[data-quote]')?.innerText.includes('from a seat of the project'))", 'the reply does not show its message')
await until("!document.querySelector('[data-form=say] [data-quote]')", 'the reply stays in the message box')
// a message to an agent is a message: it makes no work, and the switch for an order is off
await js("document.querySelector('[data-chat=alice]').click()"); await until("document.getElementById('say:alice')", 'the chat of alice does not open')
const cards = await js("fetch('/api/state').then((r) => r.json()).then((s) => s.work.length)")
await js("(() => { const t = document.getElementById('say:alice'); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(t, 'only a message'); t.dispatchEvent(new Event('input', { bubbles: true })) })()")
await js("document.querySelector('[data-form=say] [type=submit]').click()")
await until("[...document.querySelectorAll('[data-from=me]')].some((e) => e.innerText.includes('only a message') && !e.innerText.includes('Order'))", 'the message to an agent is not a plain message')
if (await js("fetch('/api/state').then((r) => r.json()).then((s) => s.work.length)") !== cards) fail('a message to an agent became work')
await js("document.querySelector('[data-chat=all]').click()"); await until(shown, 'Everyone does not open')
// the number on Chat is what the list shows as new: no lines of the chat itself, no chats of another project
const chatNumber = `Number(/^Chat, (\\d+) new$/.exec([...document.querySelectorAll('nav button, nav a')].map((b) => b.getAttribute('aria-label') ?? '').find((l) => /^Chat(,|$)/.test(l)) ?? '')?.[1] ?? 0)`
const rowsNew = "[...document.querySelectorAll('[data-chat] [aria-label*=\"ew answer\"]')].reduce((n, e) => n + Number(e.innerText), 0)"
execFileSync('python3', ['-c', "import sqlite3,sys,time; c=sqlite3.connect(sys.argv[1]); [c.execute(\"insert into messages(sender,recipient,text,at) values(?,'user','an answer for you',?)\",(s,time.time())) for s in ('system','ghost','alice')]; c.commit()", `${process.env.COWTREE_HUB}/hub.db`])
await until("fetch('/api/state').then((r) => r.json()).then((s) => s.messages.filter((m) => m.text === 'an answer for you').length === 3)", 'the test messages are not in the chat')
await until(`${rowsNew} === 1`, 'the list does not show the new answer'); await wait(1500)
if (await js(chatNumber) !== 1) fail(`Chat says ${await js(chatNumber)} new and the list shows 1`)
await js("localStorage.setItem('cowtree.project', 'other'); setTimeout(() => location.reload(), 50); 1"); await wait(500); await until("document.querySelector('[data-chat=all]')", 'the chat list does not come back')
if (await js(chatNumber) !== 0) fail('Chat counts the chats of a project that is not shown')
await js("localStorage.removeItem('cowtree.project'); setTimeout(() => location.reload(), 50); 1"); await wait(500); await until(`${chatNumber} === 1`, 'the number is lost after a reload')
await js("document.querySelector('[data-chat=alice]').click()"); await until(`${chatNumber} === 0 && ${rowsNew} === 0`, 'all chats are read and the number is not 0')
await js("document.querySelector('[data-chat=\"#lykafrica\"]').click()")
await press('Phone camera'); await until("document.querySelector('[aria-label=\"Code to scan\"] path')", 'no code to scan')
await press('Cancel'); await until("!document.querySelector('[aria-label=\"Code to scan\"]')", 'the code stays')
if (await js("fetch('/api/state').then((r) => r.json()).then((s) => !!s.phone)")) fail('the link is open after Cancel')
await js("fetch('/api/phone', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ what: 'open', room: '#lykafrica' }) }).then((r) => r.json()).then((d) => fetch(d.code.url, { mode: 'no-cors' })).catch(() => 0)")
await js("location.hash = 'design'; 1")

// with a note: it is written as the mock writes it, by its own address
await js("fetch('/api/state').then((r) => r.json()).then((s) => { const m = s.mocks.find((x) => x.title === 'Second'); return fetch(`/mock/${m.id}/${m.token}/.draft`, { method: 'POST', body: JSON.stringify({ sid: 'home', screen: 'Home', status: 'ok', note: 'kept words', version: 1, at: Date.now() }) }) }).then((r) => r.ok)")
await js('setTimeout(() => location.reload(), 50); 1'); await wait(500); await press('Second'); await until("document.body.innerText.includes('kept words')", 'the note is not shown')

// Send right after the last letter: the mock itself tells of them 400 ms later
const click = async (x, y) => { const at = await js(`(() => { const r = ${frame}.getBoundingClientRect(); return [r.x + ${x}, r.y + ${y}] })()`); for (const type of ['mousePressed', 'mouseReleased']) await send('Input.dispatchMouseEvent', { type, x: at[0], y: at[1], button: 'left', clickCount: 1 }) }
await wait(800); await click(50, 220); await until("document.body.innerText.includes('Write what must change')", 'a change with no words says nothing')
await press('Submit this screen'); await until("document.body.innerText.includes('Write what must change on Pay first')", 'a change with no words is sent')
await click(50, 130); await send('Input.insertText', { text: 'the last ' }); await wait(600); await send('Input.insertText', { text: 'letters' }); await press('Submit this screen')
await until("document.body.innerText.includes('It is in your chat')", 'the note is not sent')
await until("document.body.innerText.includes('1 not sent yet')", 'a sent note still counts as waiting')

// the mock asks with its own Submit button: nothing goes out until the person presses Submit in cowtree
const asked = "document.querySelector('[role=dialog]')?.innerText.includes('Submit this screen?')"
await click(50, 130); await send('Input.insertText', { text: ' and more' }); await wait(600); await click(50, 280)
await until(asked, 'Submit in the mock does not ask'); await press('Submit'); await until(`!(${asked})`, 'the question stays after Submit')

// an update: the page loads again by itself, with the mock and the typed text
const box = "[...document.querySelectorAll('textarea')].find((t) => t.offsetParent)"
await until(box, 'no answer box')
await js(`(() => { const t = ${box}; Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(t, 'half a sentence'); t.dispatchEvent(new Event('input', { bubbles: true })) })()`)
await js("window.old = 1; const f = window.fetch; window.fetch = async (a, b) => { const r = await f(a, b); if (!String(a).includes('/api/state')) return r; return new Response(JSON.stringify({ ...(await r.json()), version: '99.0.0' }), { status: 200, headers: { 'Content-Type': 'application/json' } }) }; 1")
execFileSync(process.env.CT, ['chat', 'send', 'boss', 'hello'], { env: { ...process.env, COWTREE_SESSION: 'A' } })
await until("document.body.innerText.includes('cowtree was updated')", 'an update says nothing')
await until('!window.old', 'the page does not load again after an update')
await until(frame, 'the mock is closed after an update')
await until(`${box}?.value === 'half a sentence'`, 'typed text is lost after an update')
if (errors.length) fail(errors.join(' | '))
p.kill(); console.log('page tests passed')
