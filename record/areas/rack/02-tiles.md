# Rack: tiles

```text
Purpose:     What each tile in the rack shows, and how you act on it.
Depends on:  01-window (01-window.md), and 01-claude-code-hooks (../hooks/01-claude-code-hooks.md) for where a session's state comes from.
Decides:     The tiles' layout and states, marking a turn read or unread, the hover card, the timer, its tone, and snoozing, the dismissed list, how a tile asks for attention, starting a session from the rack, adding, renaming, and removing tiles, the hotkey, what Plates saves, and the tiles' colors and type.
```

A tile is one 60px row of the rack: a session tile for each Claude Code session, and your own tiles for anything else you want kept in view.
A session's task list extends its tile below the 60px ([01-task-list](../tasks/01-task-list.md#on-the-tile)).
On every tile, the marker on the left is its status, and the timer slot on the right shows an hourglass, which fills with yellow while a timer runs, or a violet moon while it's set for tomorrow (user, 2026-11-15 and 2026-11-16).
[The mockups](https://claude.ai/artifact/A81TcK3BfzDVyQ2qaCqgNd) draw every state on this page.

## Layout

- Tiles never change places, so a change of state never moves a tile under your cursor, and only adding or clearing a tile moves the tiles below it.
- A tile that arrives grows from nothing to its full 60px over 220ms, and one that goes shrinks out over 180ms, fading in or out with its height (user, 2026-11-15).
  The 6px gap below a tile grows and shrinks with it, so the tiles below slide rather than jump, and the rack's window grows and shrinks with them ([rack log](log.md#2026-11-15-the-racks-window-can-change-height-on-every-frame)).
  The Undo button grows in and shrinks out the same way.
  A change of state, such as a new summary line or a new color, shows at once, so a fast change can still be read (user, 2026-11-15).
- Session tiles come first, then your own tiles, with no divider or gap between the groups (user, 2026-11-15).
- On Windows, a sub-session, a session that another session started in the Claude desktop app, sits under its parent's tile, indented 26px, with a line that comes down from under the parent's marker and turns into the tile (user, 2026-11-15).
  The app's sidebar draws a session's sub-sessions the same way (user's screenshot, 2026-11-15).
  A sub-session's tile keeps its right edge flush with the other tiles', so it's 26px narrower for each level it's indented.
  A sub-session's own sub-sessions sit under it, 26px further in, with their line coming down from under its marker, as the app's sidebar nests them (user, 2026-11-16).
  The rack nests two levels deep, so a session that a second-level sub-session started sits at the second level too, drawn as that sub-session's sibling, and no tile is more than 52px narrower than one at the top level (user, 2026-11-16).
  When another sub-session of the same parent sits further down, a sub-session's line also runs on past its tile, and past its own sub-sessions, to meet that sub-session's line, so a family's lines have no breaks (user, 2026-11-16).
  [01-core](../core/01-core.md#tiles) says where a sub-session's tile goes.
  A sub-session's tile is indented only while its parent's tile is above it with nothing but indented tiles between them, so one that sits anywhere else, such as one that came back on its own while its parent stays dismissed, keeps its place without the indent.
- A session tile's marker is a circle, and your own tile's is a square.
- A title wraps to two lines when the tile has no summary line, and truncates after the second.
- Hovering a tile lays 3.5% white over its background, so a tinted tile keeps its tint.

## Session tiles

| State | Starts when | The tile shows |
| --- | --- | --- |
| New | the session starts | the tile grows in, and its background then brightens blue once |
| Working | Claude starts a turn, such as when you send a prompt | a blue dot that breathes on a 2.4s cycle, and a blue summary line of what Claude last wrote or is doing, such as "Reading plan.md" ([01-claude-code-hooks](../hooks/01-claude-code-hooks.md#titles-and-summaries)) |
| Your turn | Claude finishes a turn that asks you something or calls `ping` ([02-waits-and-pings](../tasks/02-waits-and-pings.md#what-a-ping-does)), or you interrupt Claude or deny a tool | an amber dot, an amber summary line, and a timer that starts on its own; the summary line is the first line of Claude's last message, or the ping's message, or "Interrupted", or "Denied: " and what you denied, such as "Denied: rm -rf target"; once you've read the turn, by opening the session in the Claude desktop app, clicking its tile, or marking it read, the dot becomes an amber ring, the summary line takes the secondary text color, and the timer stops, since the reply is still yours but the turn no longer needs your attention (user, 2026-11-15 and 2026-11-16) |
| Unread | Claude finishes a turn that asks you nothing, as [01-claude-code-hooks](../hooks/01-claude-code-hooks.md#events) tells, or you mark a done tile unread | a green dot, the first line of Claude's last message in the text color, as a new message would be, and a background that brightens green once, with no timer, since the turn wants reading but no response (user, 2026-11-15 and 2026-11-16) |
| Done | you open an unread session in the Claude desktop app, click its tile, or mark it read | a gray dot, and the first line of Claude's last message in the secondary text color, with no timer and no tint, since the session doesn't need you (user, 2026-11-15 and 2026-11-16) |
| Waiting | Claude ends a turn by calling `wait`, such as while a pull request's checks run | what [02-waits-and-pings](../tasks/02-waits-and-pings.md#the-waiting-state) gives |
| Needs approval | Claude asks you to approve a tool, or asks you a question, which the hover card calls "Needs your input" | an orange dot, what Claude wants to do or asks as an orange summary line, such as "Wants to run: cargo test -p collector" or "Asks: Which design?", and a timer that starts on its own |
| Ended | the session ends | a dimmed ring for its marker, "Ended · clears in 27m" as its summary line in the muted color (user, 2026-11-15) |

[01-claude-code-hooks](../hooks/01-claude-code-hooks.md#events) says which hook event starts each state.

- A turn that ends with background agents still running keeps its tile working, unless its wrap-up, the `mcp__ccd_turn__wrap_up` call the Claude desktop app has Claude make at a turn's end, asks you something (user, 2026-11-15).
  It stays working because an agent's report starts a new turn ([hooks log](../hooks/log.md#2026-11-15-stop-lists-the-tasks-still-running-and-a-background-agents-report-starts-a-new-turn)).
  Its summary line names what runs: for one task, its `type` and `description`, such as "Agent: Review the diff", and for several, how many, such as "2 agents running", or "3 tasks running" when their types differ (user, 2026-11-23).
  It never says "Waiting on", which is the [waiting state](../tasks/02-waits-and-pings.md#the-waiting-state)'s summary line.
  [01-claude-code-hooks](../hooks/01-claude-code-hooks.md#background-tasks) says which tasks count.
- On Windows, clicking a session tile opens that session in the Claude desktop app, and clicking the tile of a session the app doesn't keep, such as one in a terminal, does nothing ([01-claude-code-hooks](../hooks/01-claude-code-hooks.md#opening-a-session)).
- Right-clicking a tile's text opens its menu, in a popup at the pointer like the timer's menu (user, 2026-11-16).
  On a session's tile, the menu's first row, "New session here", opens the Claude desktop app's page for a new session with the session's folder chosen, as [01-claude-code-hooks](../hooks/01-claude-code-hooks.md#starting-a-new-session) says (user, 2026-12-01).
  Its last row takes the tile off the rack: "Dismiss" on a session's tile, "Clear" on an ended session's, and "Remove" on your own (user, 2026-11-27).
  On a tile at your turn, unread, or done, a row above it marks the turn.
  On a turn you haven't read, the row is "Mark as read", which marks the turn read as opening the session would, and leaves the session closed.
  On a turn you've read, it's "Mark as unread": a done tile goes back to unread, a your-turn tile's amber ring goes back to an amber dot, and the tile brightens once, as a tile that needs you does, and starts no timer.
  Right-clicking the timer slot opens the timer's menu on every tile.
  The tiles have no × of their own, since an × that showed on hover took room from the tile's text, and the text jumped as the pointer arrived, moving a pull request chip from under the pointer on its way to it (user, 2026-11-27).
- A summary line draws text between backticks in a monospace font on a background of 8% white, and text between double asterisks in bold, and leaves out the backticks and asterisks (user, 2026-11-15).
  Text between single asterisks or underscores is in italics, and bold, italics, and a link can hold code, as in `` **`Dialog`:** ``.
  On macOS, italics draw upright, since Plates hands GPUI only Inter's four upright faces and GPUI picks the nearest of them (read in gpui-pre-apple 0.3.12, src/text_system.rs, `load_family` and `font_id`; [rack log](log.md#2026-11-27-italics-and-code-inside-bold-were-the-commonest-markdown-the-tiles-drew-as-raw-marks)).
  Whether they slant on Windows is unverified until a tile with italics shows there.
  An underscore inside a word, as in tile_pulls, stays, and a backslash before a mark, as in `\*`, shows the mark.
  A summary line draws a Markdown link, `[text](target)`, as its text with a 1px underline in the line's color at 45% opacity, and the link can't be clicked (user, 2026-11-15).
  An image, `![text](target)`, draws as a link does.
  A line that's a table row, such as `| Width | First row |`, shows its cells joined by " · ", as "Width · First row".
  A `<br>` outside code, in a summary line or in a cell of the hover card's table, is a space.
  A message that opens with a code fence shows the first line inside the fence, and one that opens with a horizontal rule shows the line after it (user, 2026-11-27).
  The line from inside the fence shows as written, marks included, since it's code ([rack log](log.md#2026-11-27-the-markdown-rules-read-commands-and-search-patterns-as-markdown-too)).
  A summary line Plates builds from a tool call, such as `Wants to run: rm -rf build/*/cache/*` or `Searching for impl.*Display.*for`, shows what it takes from the call as written, marks included, so backticks in a description stay backticks.
  Plates puts a backslash before each mark in it that would start Markdown, and the tile drops the backslash as it draws the line ([rack log](log.md#2026-11-27-the-markdown-rules-read-commands-and-search-patterns-as-markdown-too)).
- Session tiles can't be renamed ([01-aims](../product/01-aims.md#non-goals)).
- A session with a pull request shows it as a chip at the end of its title, as [04-pull-requests](04-pull-requests.md) describes.
- A session whose task list has any tasks has a bar under the tile's top that counts them by who holds each, and clicking the bar opens the list inside the tile ([01-task-list](../tasks/01-task-list.md)).
- An ended tile clears itself 30 minutes after the session ends, and its menu's "Clear" clears it at once.
  A timer holds it past the 30 minutes while the timer is set for tomorrow, and once a timer has run out, until you click the tile (user, 2026-11-16).
  While a timer holds it, its summary line says only "Ended".
- Dismissing any other session shrinks its tile out, with an Undo button for 5s, and the session is read and its timer stops (user, 2026-11-15).
  A dismissed session stays off the rack while it works, compacts, or is opened, and comes back once it needs you again, with an approval, a question, an unread turn, or an MCP server's request, or once you send it a prompt you typed (user, 2026-11-15).
  A subagent's report or a task notification fires `UserPromptSubmit` too ([01-claude-code-hooks](../hooks/01-claude-code-hooks.md#events)), but brings the session back only if its turn ends needing you.
  It comes back after the last session tile, or for a sub-session where [01-core](../core/01-core.md#tiles) says.
  A dismissed session that ends doesn't come back.
- Dismissing a session takes the sub-sessions indented under its tile along, and they shrink out with it, keeping their indent (user, 2026-11-17).
  The Undo brings them all back, so a session that ended shows the Undo too while a sub-session that went with it hasn't ended.
  Each sub-session comes back on its own once it needs you, as any dismissed session does.

## The hover card

Resting the pointer on a session tile's text for 400ms opens its hover card: a popup window of its own, as each menu in [01-window](01-window.md#menus) is, 360px wide, which grows out of the tile over the rack and shows what the tile cuts short (user, 2026-11-15).

- Each move of the pointer starts the wait again, so a pointer crossing the rack opens no card.
  The timer slot sits beside the tile's text, so a pointer on its way to it, or resting on it, opens none either.
  Resting on a pull request chip opens the chip's pop-out instead ([04-pull-requests](04-pull-requests.md#the-pop-out)).
- Clicking a tile, or its card, opens the session the card would show, so that tile's card doesn't open again until the pointer has left the tile (user, 2026-11-16).
- The card grows from the tile's own rectangle to its full size over 180ms, easing out, and its text shows once it's full size, without a fade (user, 2026-11-15).
  It grows right and down from the tile's top-left corner, left from the tile's right edge where the monitor's work area leaves no room on the right, and up from the tile's bottom edge where it leaves no room below.
- It can reach past the rack's edges, and it closes as soon as the pointer is off both the card and the tile.
- Clicking the card's title, state, scrolling part, or wrap-up's box outside its choices does what clicking the tile does, so the card has no Open button (user, 2026-11-16).

From the top, the card shows:

1. The tile's marker, its title on up to two lines, and the session's state in words with how long it has been in it, such as "Your turn · waiting 12m".
2. What the session's state calls for, as the table below gives it, in a part that scrolls once it's taller than 300px, so a long message can be read whole while the rest of the card stays in place (user, 2026-11-15).
3. For a tile at your turn, unread, done, waiting, or ended whose turn called the wrap-up, the wrap-up's box, which the bullets below describe.
4. For a sub-session whose parent's tile is on the rack, "Started from" and the parent's title in quotation marks.
5. The session's folder and its branch, such as "plates · main".
6. The timer's controls, except on an ended tile, in two rows as the timer menu's two parts are: after the hourglass, a chip for each length to remind you in, and after a gray moon, a chip for each length to snooze for and Tomorrow (user, 2026-11-16).
   A divider runs above items 4 and 5, and another above the timer's controls, since under one divider the folder line read as part of the timer (user, 2026-11-16).
   While a timer runs, they're the time left, such as "Reminder in 4m", and a Cancel chip.
   The menu's hours aren't chips too, since ten chips crowd the card (user, 2026-11-16).

| State | The scrolling part shows |
| --- | --- |
| Working, with background agents running | Claude's last message, the agents it waits on, and then the summary line |
| Working, with the Claude desktop app's plan and no background agents running | the plan's steps, one line each, in order, and the summary line, as the bullets below describe (user, 2026-11-21) |
| Working | the turn's newest four tools in words, oldest first, in the muted color, each after a check, or a cross for one that failed, and then the summary line in the working text color, after three dots that light in turn every 400ms (user, 2026-11-16) |
| Needs approval | the summary line, and below it the whole command, for a shell command |
| Your turn, unread, done, waiting, or ended | Claude's last message, or for a turn with neither a message nor a wrap-up, the summary line |

- The app's plan is the list of steps the Claude desktop app has Claude keep for a request, which the app shows under Claude's latest message, and Plates follows it from the hooks ([01-claude-code-hooks](../hooks/01-claude-code-hooks.md#the-apps-plan)).
  It says which step of the request the work is on, and the turn's newest tools, such as "Editing card.rs", don't (user, 2026-11-21).
- A completed step has a Done task's mark, the step in progress a Doing task's, and a pending step a To do task's, as [01-task-list](../tasks/01-task-list.md#the-open-list) draws them.
  The step in progress is in the text color, and the others in the muted color.
- The summary line and its three dots follow the last step, as they follow the tools in a turn with no plan, since under the step in progress they read as squeezed into the list (user, 2026-11-21).

- The card shows at most 12,000 characters of Claude's last message, cut at a space, with "…" where it stops, and draws it as paragraphs: a heading loses its #s and is 12.5px semibold, and a fenced code block is in the monospace font.
  A heading takes one to six #s and a space, so a line that starts with an issue number, such as "#503 merged", is a paragraph.
  A fence of backticks closes at a line of only backticks, at least as many as opened it, so a fence of four can hold a line of three, and a fence of tildes, `~~~`, closes the same way at tildes.
  A quote loses its >s and keeps the headings and list items inside it, so a quoted numbered item is a numbered item.
  A fence or a table inside a quote draws as paragraphs, since Claude's messages held none ([rack log](log.md#2026-11-27-italics-and-code-inside-bold-were-the-commonest-markdown-the-tiles-drew-as-raw-marks)).
- A list item's marker sits in a gutter of its own, so the item's wrapped lines line up with its text, as the Claude desktop app draws a list (user, 2026-11-16).
  The marker is a • for a `-`, `*`, or `+` item, the item's number and the period or parenthesis after it, as written, such as "2." or "2)", or for a task item, ▢ for an open box and ✓ for a checked one.
  An item nests one level under the nearest item above it that's indented less, by any number of spaces, and each level sits 14px further in, to at most 28px.
- A table is a grid of one-line cells, with its header in semibold in the secondary text color over a rule of 14% white, and a rule of 6% white between rows (user, 2026-11-23).
  It has 6px more room above and below it than a paragraph has, so two tables in a row read as two (user, 2026-11-23).
  Each column is as wide as its widest cell, and its cells sit left, centered, or right as its rule row says, such as `:-:` for centered.
  A table wider than the card scrolls sideways under a trackpad swipe or a horizontal wheel, and a vertical swipe or wheel over it scrolls the card, since cells wrapped to fit the card read as a jumble (user, 2026-11-23).
  A sideways trackpad swipe scrolled a table (measured on macOS 26.5.2, 2026-11-23, [rack log](log.md#2026-11-23-a-gpui-div-that-scrolls-sideways-has-to-be-a-flex-container-or-its-content-never-overflows-it)), and the rest is read in gpui-pre 0.3.12, src/elements/div.rs, `Interactivity::paint_scroll_listener`, with `restrict_scroll_to_axis`.
  A mouse with only a vertical wheel can't scroll a table sideways, and the card is only a preview of the session, so it goes without (user, 2026-11-23).
  A cut in a table falls after its last whole row, with a row of "…" under it.
- The card runs in the order the Claude desktop app draws a session, with what came first at the top, so it reads like the session it opens (user, 2026-11-15).
- The wrap-up's box holds what the app draws under Claude's last message, in its order: the recap in the secondary text color, then the question in the your-turn text color, then its choices, one for each of the wrap-up's `actions` (user, 2026-11-15; read in the wrap-up tool's own description, Claude desktop app 5.11492.5.0, which says the app draws its box under the message Claude writes after the call).
  It sits below the scrolling part, so the question stays in view however far the message scrolls (user, 2026-11-15).
- Clicking one of the choices answers the session with it: Plates opens the session, as clicking the tile does, and presses the app's own button for that choice once the app shows that button, as [01-claude-code-hooks](../hooks/01-claude-code-hooks.md#answering-a-wrap-up) describes (user, 2026-11-15 and 2026-11-16).
  On Windows, the app shows the session, and its message box takes keyboard focus ([hooks log](../hooks/log.md#2026-11-15-ui-automation-can-press-a-sessions-wrap-up-button-and-send-a-message-from-its-message-box)); whether the app comes in front of another app's window is unverified, as [01-claude-code-hooks](../hooks/01-claude-code-hooks.md#opening-a-session) says.
  On macOS, the press needs Plates turned on under Accessibility in System Settings, and a choice you click before then has macOS offer to open that setting, as [01-claude-code-hooks](../hooks/01-claude-code-hooks.md#answering-a-wrap-up) says.
  If the button doesn't show, the session stays open for you to answer there.
- A session whose file in the app Plates can't read has no title Plates can match, so the card only names its choices.

## Starting a session

The rack's last row holds two phantom tiles, drawn as dashed outlines: a wide one that opens the Claude desktop app's page for a new Claude Code session, and a square one at its right, 6px from it, that adds [a tile of your own](#your-own-tiles).
The wide one takes the row's left and most of its width, since you start sessions far more often than you add a tile of your own (user, 2026-12-01).

- The wide phantom tile shows a +, "New session", and the hotkey's name, fainter.
  The name is written without spaces, "Ctrl+Shift+Space", since with spaces the three reach the tile's border at the rack's width (user, 2026-12-01).
  Clicking it, or pressing the hotkey from any app, opens the Claude desktop app's page for a new Claude Code session, as [01-claude-code-hooks](../hooks/01-claude-code-hooks.md#starting-a-new-session) says, and leaves the rack where it is.
- The hotkey is Ctrl + Shift + Space on Windows and ⌃⇧Space on macOS, registered for the whole system, through `RegisterHotKey` on Windows and Carbon's `RegisterEventHotKey` on macOS, which needs no Accessibility permission (documented, [RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey), [RegisterEventHotKey](https://developer.apple.com/documentation/carbon/1514524-registereventhotkey), as of 2026-11-16).
  If another app already holds the shortcut, Plates logs that and goes on without it.
- A session tile's menu opens the same page with that session's folder chosen, as [Session tiles](#session-tiles) says.

## Your own tiles

- Your own tile has a gray square marker and a title, and shows no time except a timer you start ([01-aims](../product/01-aims.md#non-goals)).
- The square phantom tile is 60px on each side, a tile's height, and shows only a pencil at its center (user, 2026-12-01).
  Clicking it turns the rack's last row into an inline name field, and no shortcut opens it.
  Enter adds the tile, and Esc cancels.
- After the text, the new tile's field shows two keys, which you can also click: a reminder, then Enter (user, 2026-11-16).
  The reminder reads "Tab" beside a gray hourglass until you press Tab, and each Tab steps it through 5, 10, 15, 20, and 30 minutes and 1 hour, the timer menu's "Remind me in" lengths, then back to none, while Shift+Tab steps back.
  Once set, it shows the length beside a yellow hourglass, such as "10m", and Enter adds the tile with that timer running.
  Clicking the reminder steps it as Tab does, and clicking Enter adds the tile as Enter does.
- A click anywhere on the rack outside the field closes it without adding or renaming the tile, as Esc does (user, 2026-11-16).
- Double-clicking your own tile turns its title into the same inline field, to rename it.
- Removing your own tile, from its menu, moves it to [the dismissed list](#the-dismissed-list) and shows an Undo button for 5s (user, 2026-11-15 and 2026-11-16).

## Swiping a tile away

On a trackpad, swiping two fingers sideways over a tile's top does what its menu's last row does: it dismisses a session or removes your own tile, each with the same Undo, and clears an ended session's tile at once (user, 2026-11-16).
The phantom tiles don't swipe, and no swipe starts while a name field is open.
We've read how macOS and Windows deliver the swipe but measured neither, as the last bullet says.

- Once your fingers have moved 8px, a swipe that moved more sideways than up or down slides the tile, and any other swipe leaves it alone until your fingers lift.
- The tile slides with your fingers, fading to 79% opacity at 96px and 30% at 320px, and the window's edges cut it off, since its row reaches out through the rack's padding and border (user, 2026-11-16).
- A session's tile slides with the sub-sessions indented under it, and with the lines from its marker down to theirs, since dismissing it takes them along.
- A session with sub-sessions doesn't swipe away, since a swipe that took the sub-sessions along was too easy to make by accident (user, 2026-11-27).
  Its tile follows your fingers against a growing pull, as iOS pulls a list past its end: 23px when your fingers have moved the 96px that takes another tile off, and never past 40px.
  When your fingers lift, it slides back over 180ms however far or fast they went, and its menu's "Dismiss" still takes it off, sub-sessions and all.
- The Undo row a removed tile leaves swipes away the same way, which keeps the removal, as waiting out its 5s does (user, 2026-11-16).
- When you lift your fingers, any other tile slides out over 180ms if it slid 96px or more either way, about a third of its width.
  It also slides out if it slid at least 20px and, in the 60ms before the lift, your fingers carried it on that way at 600px/s or faster.
  Otherwise it slides back into place over the same 180ms.
- On macOS, the scrolling that coasts on after your fingers lift moves nothing, and on Windows it moves the tile, as the last bullet says.
- A swipe doesn't move the pointer, so the hover card's 400ms wait would run out mid-swipe.
  Once a swipe goes sideways, Plates closes the tile's card, and it doesn't open again until the pointer leaves the tile, as after a click.
- On macOS, GPUI passes a trackpad's scroll on with AppKit's phases: `Started` as the scroll begins, `Ended` as your fingers lift, and the coasting that follows as `Moved` (read in gpui-pre-macos 0.3.12, `src/events.rs`, `platform_input_from_native`, the `ScrollWheel` arm).
  That AppKit sends `Ended` at the lift is unverified until a Mac run swipes a tile.
  On Windows, GPUI reads a precision touchpad's scrolls through DirectManipulation, and sends `Ended` only once the coast has stopped, with the coast as `Moved` (read in gpui-pre-windows 0.3.12, `src/direct_manipulation.rs`, `OnViewportStatusChanged` and `OnContentUpdated`).
  So on Windows the tile would follow the coast as if your fingers still moved, and how that feels is unverified until someone swipes a tile there.

## The timer

- Clicking the hourglass starts a 5-minute timer.
  Right-clicking it, or a force click on a Mac trackpad, pressing on past the click, opens a menu in a popup at the pointer that can reach past the rack's edges, one length to a row, in two parts (user, 2026-11-15 and 2026-11-16):
  - "Remind me in": 5, 10, 15, 20, and 30 minutes, and 1 hour, which start a timer and keep the tile on the rack, and picking one while a timer runs starts it over
  - "Snooze": a row for each length [Snoozing](#snoozing) lists, which takes the tile off the rack until then (user, 2026-11-16 and 2026-11-27)
- A force click opens the menu at the deeper press, and the click it ends in starts or cancels no timer (user, 2026-11-16).
- A grid of chips for the minutes, above a list of the rest, didn't sit well beside the list's rows, whether the chips were filled, outlined, or inset.
- A timer that starts, by your click or on its own, first rotates the hourglass a half turn over 500ms, as you'd turn one over to start it, and the yellow shows once it's upright (user, 2026-11-16).
- While a timer runs, yellow fills the hourglass from the bottom up: it starts over the bottom bar, so a timer that just started shows yellow at once, and the yellow rises steadily to the top bar as the time runs out (user, 2026-11-16).
  It fills the whole icon rather than the lower bulb as sand would, since the lower bulb alone is too small to read at 20px.
  Hovering a running hourglass dims the yellow, and clicking it cancels the timer (user, 2026-11-16).
  The hourglass shows no × on hover: the dimming already says a click cancels, and an × we tried there crowded the 20px icon.
  After a click on the hourglass starts a timer, the yellow stays bright until the pointer leaves the hourglass, since dimming at once would look as if the click had canceled the timer it started (user, 2026-11-16).
- A session tile starts a 5-minute timer on its own when it moves to your turn or needs approval, and the timer stops when the session moves to working or ends.
- Reading a turn at your turn, by clicking its tile or opening the session in the app, stops its timer, and no timer starts again until the session's next turn, since opening a session is enough to read it (user, 2026-11-17).
  A timer you set or canceled yourself during the turn is yours, and no look stops it.
  Approvals and questions keep their timer when you look, so they need no reminder of their own.
- When the timer runs out, the tile is time-up, and that becomes its status:
  - your own tile's square turns yellow, and the tile takes a yellow tint
  - a session tile takes a tint of its own status color, amber for your turn and orange for an approval, and its dot keeps showing Claude's state
  - the timer slot's hourglass stays full of yellow, where a running timer's fill ends, so the tile's yellow reads as the timer having run out, and clicking it turns it over to start another 5 minutes, so hovering it doesn't dim it as it does a running timer (user, 2026-11-16), while clicking anywhere else on the tile clears time-up
- A timer runs on the wall clock, whether or not anyone is at the desk.
- Plates rings a soft tone when a timer runs out, once however many run out together, for every timer, yours or one a session started on its own, for a snoozed tile coming back (user, 2026-11-17), and at once for a ping ([02-waits-and-pings](../tasks/02-waits-and-pings.md#what-a-ping-does)).
  It rings only for a timer that ran out in the last 5s, so a timer that ran out while the computer slept, or while Plates was closed, rings nothing, and the tile brightens again once you're back instead.
  On Windows, the tone and the tile's brighten wait while you're busy, and a tone that waited still rings when it's let through, however long ago its timer ran out, as [03-holding-pings](03-holding-pings.md) describes.
  The tone is one strike of a felt mallet on a glass bar at A5, chosen as a nudge rather than a call (user, 2026-11-17).
  It falls about 3.5 dB every 100ms, from -21 dBFS in its first 100ms to -63 dBFS by 1.3s, and measures -26.8 LUFS, 1 dB under macOS' Glass (measured on macOS 26.5.2, 2026-11-17, [rack log](log.md#2026-11-17-the-timers-tone-is-a-felt-mallet-strike-on-a-glass-bar-and-three-measures-tracked-what-the-user-heard)).
  Plates builds it at 48 kHz in 24-bit stereo, as Glass, Ping, Tink, Pop, and Purr are, and plays it with `NSSound` on macOS and `PlaySoundW` on Windows.
  We haven't heard it on Windows, so we don't know whether `PlaySoundW` plays the 24-bit file or Plates falls back to its 16-bit copy; a timer running out on Windows 11 would settle it, as the [rack log](log.md#2026-11-17-the-timers-tone-is-a-felt-mallet-strike-on-a-glass-bar-and-three-measures-tracked-what-the-user-heard) says.
- The bell at the left of the rack's grip band turns the tone on and off, and has a line through it while the tone is off (user, 2026-11-17).
  Turning the tone on plays no tone (user, 2026-11-17), and swings the bell on its loop for 600ms, as iOS' bell does when you flip the ring switch to ring.
  Turning it off draws the line through the bell without a swing, since a swing is the bell ringing (user, 2026-11-17).
  The tone's on until you turn it off.
- The timer slot's icon, divider, and hover highlight are translucent white, so they take on a tile's tint without adding a color of their own (user, 2026-11-15).

### Snoozing

Snoozing a tile takes it off the rack until a time, for a session you can't act on for a while, or one of your own you'll deal with later (user, 2026-11-16):

- The timer's menu snoozes a tile for 1 hour, 2 hours, 4 hours, or until tomorrow, and the hover card's 1h, 2h, 4h, and Tomorrow chips do the same.
- Until tomorrow means until 4:00 the next morning, local time, so the tile is back whenever you sit down.
  Before 4:00, a night that went past midnight still counts as the day before, so it then means the coming 4:00.
  Plates takes the offset from UTC when you snooze, so on a night the clocks change, the tile comes back at 3:00 or 5:00 by the new time.
- A snoozed tile waits for its time whatever its session does, since you snoozed it as one you can't act on yet.
  Its session's events still keep it up to date, and a session that ends while snoozed goes for good.
- At its time, the tile comes back time-up, where a new tile of its kind would go: a session's after its parent's family or the last session tile, and your own after your others.
- Snoozing a session takes the sub-sessions indented under its tile along until the same time, as dismissing it does (user, 2026-12-09).
  They come back with it, at its time or when you wake it, each under its parent.
  The moon counts and lists only the session, and a sub-session that needs you while snoozed puts the orange dot on the count.
- While any tile is snoozed, a violet moon with their count sits at the right of the grip band, level with the grip, its badge 8px inside the rack's border at the top and at the side, and on the docked strip, a violet moon follows the pips.
  The count takes a small orange dot while a snoozed session needs you, which leaves the session snoozed.
- Clicking the moon lists the snoozed tiles, each with its marker as it stands now, its title, and when it comes back, on the 12-hour or 24-hour clock the OS shows you, such as "Returns 4:30 PM" or "Returns tomorrow 04:00" (user, 2026-11-16).
  The list opens 4px under the moon's badge, leaving the badge whole, and to its left, its right edge on the tiles' right edge, so it stays within the rack's width, and clicking the moon again closes it (user, 2026-11-16).
  Clicking one brings it back now, as it stands, with no timer.
- Violet is a snooze's color, apart from yellow's timer running now (user, 2026-11-16).
  A tile that Plates 0.1.0 set for tomorrow, without snoozing it, shows a violet moon in its timer slot, "Reminder tomorrow" in the hover card, and a violet outline on the docked strip.
  Hovering the moon dims it, and clicking it cancels the reminder.
- The moon's list leaves out the tiles you remove or dismiss from their menu or with a swipe, which [the dismissed list](#the-dismissed-list) lists.

## The dismissed list

The dismissed list holds the sessions you dismiss and your own tiles you remove, from their menu or with a swipe, until you bring them back or clear it (user, 2026-11-16).
Its heading says "Dismissed", and the Undo row a tile leaves starts with "Dismissed" for a session and "Removed" for your own tile, as the menu row that took it off does, then the tile's title in quotes (user, 2026-12-01).
Neither says "archive", since that's what the Claude desktop app calls taking a session away for good.
While it holds any, its badge sits in the grip band: an archive-box icon and the count, in the muted color, left of the moon, or in the moon's place while no tile is snoozed.

- An ended session's tile you clear goes for good, with no Undo.
- A session archived in the Claude desktop app goes for good, whether its tile is on the rack, in the dismissed list, or snoozed, as [01-claude-code-hooks](../hooks/01-claude-code-hooks.md#sessions-the-app-archives) says.
- Your own tile waits there without its timer, and an Undo in its 5s puts it back with the timer it had.
- A dismissed session's events keep its marker current, and it leaves the list when it comes back on its own, as [Session tiles](#session-tiles) says, or when it ends, which drops it for good.
- A dismissed sub-session has no row of its own while its parent is dismissed too, and comes back with the parent's row, under it.
- Clicking the badge opens a list of the tiles, newest first, where the moon's list opens, and the list scrolls past 8 rows.
  Each row shows the tile's marker as it stands now and how long ago you removed or dismissed it: "just now" under a minute, then "12m ago", "3h ago", "yesterday" from 24 to 48 hours, and "4d ago".
- Clicking a row brings the tile back to the rack as it stands now, in the place [Snoozing](#snoozing) gives a tile that comes back, and clicking the badge again closes the list.
- Clear all, in the list's heading, forgets them: your own tiles go for good, and the dismissed sessions leave the list but stay dismissed until they come back on their own.
- Hovering a row swaps how long ago for an ×, which forgets that row's tile the way Clear all forgets them all, with a session's sub-sessions listed under it (user, 2026-11-17).
  The list stays open and shrinks from the bottom, and closes once it's empty.
- The list keeps the newest 50 of your own tiles you removed.

## Saving

Plates saves your own tiles, each with its timer, and those in the dismissed list, each with when you removed it, as JSON in its data folder, `%APPDATA%\Plates\` on Windows and `~/Library/Application Support/Plates/` on macOS, and loads them when it starts.
In the same folder, it saves where the rack last came to rest, as [01-window](01-window.md#launching-and-quitting) describes, and in `settings.json` whether [the timer's tone](#the-timer) is on.
It also saves the session tiles, shown and dismissed, with when you dismissed each, so a session that finished before Plates restarted, and so sends no more events, keeps its tile (user, 2026-11-15).
Each keeps its state, summary line, and timer, and the last turn's message, wrap-up, and background tasks, which its card shows.
When it starts, Plates brings each restored tile up to date with any turn that ended or began while it was closed, from the session's transcript ([01-claude-code-hooks](../hooks/01-claude-code-hooks.md#titles-and-summaries)).

## Colors and type

| Use | Color |
| --- | --- |
| Tile | `#1C1D21` |
| Text, and secondary text | `#ECEDEF`, `#A3A6AE` |
| Muted text | `#8B8E97` |
| Working and new: dot, and working text | `#74AEFF`, `#9CC4FF` |
| Your turn: dot, and text, with the dot's color also on the grip while the connection to Claude Code needs an update ([01-claude-code-hooks](../hooks/01-claude-code-hooks.md#installing)) | `#F2B441`, `#F2C46A` |
| Unread: dot, and the color it brightens to | `#5BCB8A`, `#1D3A2B` |
| Done: dot | `#5E626B` |
| Approval: dot, and text | `#FF7A45`, `#FF9B6E` |
| A running timer's yellow, and your own tile's time-up square | `#F4D35E` |
| A snooze: the moon and its count, and a reminder for tomorrow's moon, words, and outline | `#B39DFF` |
| Your own tile's marker | `#5E626B` |
| An update that's ready: the grip's dot, and the dot in the rack's menu ([01-updates](../build/01-updates.md#what-the-rack-shows)) | `#2DD4BF` |
| Time-up tints: your own tile, your turn, and approval | `#2B2715`, `#2F2616`, `#321F17` |

The type is Inter: titles at 13.5px semibold, summary lines and secondary text at 12px, and the words on the wide phantom tile at 11px.
Code in a summary line is in a monospace font each OS ships with: Consolas on Windows and Menlo on macOS.
A summary line leaves out the marks the hover card leaves out of the block the line starts, so a heading loses its #s and a quote its >, and a list item takes the card's marker, such as "•" for "- " (user, 2026-11-25).
On the hover card, Claude's text is 12px with a line height 1.35 times its size, and code blocks are 11.5px.

## Left open

- Where you change the hotkey.
