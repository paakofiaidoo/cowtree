# Changes

## 0.55.0 — 2027-01-02

- A Failed column after In progress. A card whose test fails goes there with the line of the report (`card <id> --stage failed --note "..."`), its owner hears of it, and after the fix it goes back to Testing. Finished work that fails is open again. A new pull request moves it on as before

## 0.54.2 — 2027-01-02

- The number on Chat is the number of new answers that the list shows. Before, it also counted lines of the chat itself, of removed agents and of projects that were not shown, and these could not be opened, so it never went to 0
- A chat that waits for the person also shows its number of new answers

## 0.54.1 — 2027-01-02

- A pull request found by its branch name (`T12-topic`) moves card 12 only when somebody holds that card. Before, a wrong number in a branch moved a free order of the person. A link on the card works as before

## 0.54.0 — 2027-01-02

- Every confirmed agent writes on every card: `progress <id>`, and `card <id> --stage <column> --note "what you did"`. The log and the chat show who did it. Title, product, link and percent stay with the owner, the master and the leads
- A tester reports the card of another agent done with `done <id> "<proof>"`. The owner and the checker get a message, the owner keeps the work and the points, and who reported it cannot accept it
- A message that only says "done", "started" or "testing" is refused, also without a card number
- A yes, an ok or a thank you of the person makes no card. On the page it goes to the chat. `order --card <id> "..."` puts words of the person on the card they belong to

## 0.53.5 — 2026-12-30

- Pull requests page: a switch per repository turns its merge queue on or off. The person does it there, no seat and no command is needed. It also shows when a queue waits for a red branch

## 0.53.4 — 2026-12-30

- A pull request that stopped (conflict, failed check, new code) goes to the end of the merge queue, so the list starts with the ones that can merge. One that clashes hears it at once, not only when its turn comes

## 0.53.3 — 2026-12-30

- A pull request that was merged or closed by hand leaves the queue also when the queue of its repository is off or the entry waits for a yes. Before, it stayed on the page as "In the queue"

## 0.53.2 — 2026-12-30

- The merge queue goes on by itself. Before, one red run after a merge turned the queue of that repository off until the master turned it on again by hand. Now it waits only until the newest run on that branch is green, then it merges the next one and tells the master

## 0.53.1 — 2026-12-30

- A message to an agent on the chat page is only a message. Before, "Keep as an order" was on by itself in every chat with an agent, so each message also became open work. It is off now, and goes off again after an order was sent
- Open work of an agent leaves out cards that wait for a check
- `cowtree chat talk <id>`: the master or a lead takes a card that is only a message off the board

## 0.53.0 — 2026-12-30

- Reply to one message on the chat page: every message shows its number and a Reply button. The answer shows the message it belongs to, and the agent gets that number with it. A question shows its number too
- `cowtree chat backup set <checkout> <folder>... --only md` saves only files with that ending, and leaves out linked worktrees and folders that tools make

## 0.52.1 — 2026-12-30

- Stop on the Terminals page: an agent whose terminal runs bash also hears that the person stopped the command. Before, it got only the code 130

## 0.52.0 — 2026-12-30

- A project in the chat list shows every message of its agents, as Everyone does for all: between agents, to you, from you, and in the project channel
- Every message carries its project. Everyone shows it as a tag, and so does the head of a chat with an agent. Old messages get the project that their agent has now, once, at the first start

## 0.51.0 — 2026-12-30

- New page Terminals, from a button on the Agents page: what agents type in the shared terminals, live, with colours. You only watch
- Stop this command sends Ctrl-C to the command that you see, never to a newer one. The agent hears at once that the person stopped it, and a command that does not stop says so

## 0.50.1 — 2026-12-30

- After an update the page loads again by itself, also with an open design, when the design has nothing to save. An open editor kept its old Play until a press on Reload
- Play shows a wide or very long mock at the width of a browser window, and you scroll in it. Before, it was a thin strip with no picture
- A picture of a phone can say its width in the app (`design/FORK.md`), so Play shows it at the size of a phone

## 0.50.0 — 2026-12-30

- A card follows its pull request. The link on the card, or a branch named `T12-topic`, says which one. Open: waits for a check. Merged: needs testing. A clash or a red check: back to work, and the agent hears it once
- `cowtree chat state`: your work in short. `cowtree chat show 12` and `show '#345'`: one task with its log, or one message. `start` lists 12 tasks at most and counts the rest
- `cowtree chat lock phone`: one word locks a thing that all share. `--line` waits in the line; the lock goes to the next one by itself, with a message. Tests that need the phone wait while another agent holds it
- The design editor asks before it closes or reloads a file with edits that are not saved: save, drop, or go on
- Another mock opens at once when the open design has nothing to save
- Notes on a mock say if they were sent, and only the others count as waiting. An answer that was sent does not come back in the box
- "Approved" stays on the screen after the press. A design list that cannot be read says so
- The line at the bottom of the menu says "what changed"

## 0.49.0 — 2026-12-30

- Play in the design editor shows one screen as the app shows it. A tap on a linked part goes to the next screen; Back, the list "Goes to" and the arrow keys move on
- In Play a screen can be marked OK, or changed with a comment
- Links are data on a screen (`design/FORK.md`); data that nobody sees does not ask for a new look at a marked screen

## 0.48.0 — 2026-12-30

- The profile of an agent shows its type (Claude Code, Codex), its model, the tokens of today and the size of its context now
- The model of a Claude Code session is read from its log, so it is right without the agent saying it

## 0.47.0 — 2026-12-30

- A mock with a `.fig` beside it opens in the design editor. The web view of a mock is now only for mocks without one
- Submit my notes, Approve and Disapprove are above the editor. Submit sends the marks and the person's comments, once; a second press says that nothing is new

## 0.46.0 — 2026-12-30

- A mock can have its own Submit button (`cowtree.submit()`): cowtree shows what goes out, and one press sends it
- The buttons below a mock are named Submit this screen and Submit all

## 0.45.0 — 2026-12-30

- Every chat belongs to a project: the chat list shows each project with its chats below it, and chats without a project on top
- The details of a chat show its project; pick another one there. Without a choice cowtree takes it from the work or the seat name
- `cowtree chat project <name>` links your own chat; the master or a lead links another with `--agent`
- A message in a project channel reaches every chat of that project

## 0.44.0 — 2026-12-30

- The bottom of the design editor's right panel shows the comments of the selected screen as one history, with the
  answers of agents and the done ones; with nothing selected it shows the whole page
- The OK and Change buttons are there too, and a box to write a new comment on the screen

## 0.43.0 — 2026-12-29

- Phone camera: a button in every chat shows a code; scan it, and photos from the phone go straight into that chat
- The link takes photos for one chat only, works on the same WiFi, and closes with Stop or after 8 hours (10 minutes if nobody scans it)
- A click on a project in the chat list opens its channel; before, it opened Everyone
- A project channel shows who works there, and its last 200 messages stay on the page

## 0.41.0 — 2026-12-28

- Select a screen in the design editor: a small bar marks it "This screen is OK" or "Change this screen"
- Change opens an empty comment on the screen, so you can say what must change
- The list of pages and sections shows how many screens are OK, to change, or to look at again
- When an agent changes a screen you marked, the mark becomes "Look again"; a mark set by an agent's edit is taken back
- `cowtree design marks <file>` shows the marks to agents

## 0.40.0 — 2026-12-27

- A comment on a screen in the design editor stands in the chat with the screen name; "Show in Design" goes to that place
- `cowtree design comments` lists them; `cowtree design answer <file> <id> "..." --done` answers in the thread and in the chat
- A comment is saved in the file at once when nothing else is unsaved
- An open design editor can still save after an update of cowtree

## 0.39.0 — 2026-12-27

- Send takes the newest letters of a note, also when you press it right after typing
- "Must change" with no words is not sent; the page asks what must change
- The page comes back by itself after an update
- A bare mock tab says where to approve and send
- The card has Ask for changes with a box for your words
- The design editor has no AI chat, no Share or Join room button and fetches no fonts; Outfit is inside it

## 0.38.1 — 2026-12-27

- Opening a mock no longer blanks the page, and a click on its picture opens it
- An open page reloads itself after an update and keeps your text
- A part that breaks shows a message with Reload, not an empty page

## 0.38.0 — 2026-12-27

- Send one screen note or all of them from under the mock; OK marks are kept like notes
- A new version can swap only the changed screens of an open mock
- Mock notes and answers take 20,000 characters

## 0.37.0 — 2026-12-27

- What you send on a mock shows in your chat with every screen note and link
- A new version of an open mock waits for your press

## 0.36.0 — 2026-12-27

- What you type in a mock is kept as you type: it survives a reload and a new version

## 0.35.0 — 2026-12-27

- Mocks moved into Design: To approve, Files and All mocks

## 0.34.0 — 2026-12-27

- Click the version to read what changed in every version

## 0.33.0 — 2026-12-27

- Design: an agent's change shows at once in the open editor
- A comment written in the editor reaches the agent

## 0.32.0 — 2026-12-27

- Design page: open, change and save design files
- Agents read and change the same files

## 0.31.0 — 2026-12-27

- A mock can fill the note box

## 0.30.0 — 2026-12-26

- A lead's pass releases money and sign-in merges
- Only the master or a lead writes to everyone

## 0.29.0 — 2026-12-26

- Wake button, short titles, and no done without a claim on the work board

## 0.28.0 — 2026-12-26

- Count of awake agents, five open tasks per seat, orders in their own list

## 0.27.1 — 2026-12-26

- Rows you can click are real buttons

## 0.27.0 — 2026-12-26

- A Waiting for a check column on the work board

## 0.26.1 — 2026-12-26

- Paste a picture into the writing box

## 0.26.0 — 2026-12-26

- Watch list and work come first

## 0.24.0 — 2026-12-26

- Pictures, files and voice notes in the chat

## 0.23.1 — 2026-12-26

- One line for everyone when a run ends

## 0.23.0 — 2026-12-26

- See every chat between agents and join in

## 0.22.0 — 2026-12-26

- Held merges show in For you
- Quiet messages

## 0.21.0 — 2026-12-26

- Project channels and a filter
- Private answers
- A mock opens big

## 0.20.0 — 2026-12-26

- Token view, a stop switch and a backup of the papers

## 0.19.0 — 2026-12-26

- A shared yes and shared answers
- Every agent can write to everyone

## 0.18.0 — 2026-12-26

- Run tests side by side on the Tests page

## 0.17.0 — 2026-12-25

- The pull request list loads from the hub's own copy
- The message box is ready when a chat opens

## 0.16.2 — 2026-12-25

- A queued pull request merges at once
- Runs started outside show on the Tests page

## 0.16.0 — 2026-12-25

- A merge queue for agents

## 0.15.5 — 2026-12-25

- Pick the master at the top of the page

## 0.15.4 — 2026-12-25

- Make an agent the master on the Agents page

## 0.15.3 — 2026-12-24

- Pull requests show from and into branch, with a tab per project

## 0.15.2 — 2026-12-24

- Any agent may answer everyone when the master is away

## 0.15.1 — 2026-12-24

- Comments on a work item

## 0.15.0 — 2026-12-24

- Tests page, watch list and a chat for everyone

## 0.14.2 — 2026-12-24

- A more reliable chat

## 0.14.1 — 2026-12-24

- Disapprove a mock, and see small previews

## 0.14.0 — 2026-12-24

- Agents join by themselves

## 0.13.1 — 2026-12-24

- The installer brings the new page

## 0.13.0 — 2026-12-24

- Faster: rewritten in Rust

## 0.12.2 — 2026-12-23

- A Needs testing column
- Keys stay out of the chat

## 0.12.1 — 2026-12-23

- Agents answer you in the chat on the page

## 0.12.0 — 2026-12-23

- New live page: dashboard, chat, work board, pull requests and progress

## 0.11.1 — 2026-12-23

- The master is woken only when something new waits

## 0.11.0 — 2026-12-23

- A silent master is replaced
- Sort and delete agents

## 0.10.0 — 2026-12-23

- More ways to talk, a stand-in master and a health check

## 0.9.0 — 2026-12-23

- See, approve and answer mocks on the page

## 0.8.0 — 2026-12-23

- A live page for the chat: answers, orders and invites

## 0.7.0 — 2026-12-23

- Agents talk to each other and share a terminal

## 0.5.0 — 2026-11-18

- cowtree clear removes build files and re-clones them

## 0.4.1 — 2026-11-07

- Sweep finds merged work
- Remove cleans leftover folders

## 0.4.0 — 2026-11-07

- Plugin, MCP server and a one-line installer

## 0.3.0 — 2026-11-07

- Adopt, sweep, branches and which
- Linux support

## 0.2.0 — 2026-11-06

- Settings, dedupe, status and diff
