<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# C4 — Lifecycle and concurrency

Category C4 of the [systematic audit](README.md). State: **first pass done** (2026-12-04): the queries below found no
defect beyond the two already fixed (build log rows 339 and 342); nothing is open.

**Next:** a second pass on what a grep cannot see — races between the event stream and the polls that follow it
(C1's shared queries), stale closures in long-lived callbacks (canvas pointer handlers, the lock controller's
heartbeat), and the server's goroutines under shutdown with `-race` (row 340 is the one sign so far).

## Fixed in this category

| Row | What broke | Why a grep finds the kind |
|---|---|---|
| 339 | In a development build every edit was undone as "held elsewhere": the lock controller, made in a `useState` initialiser, listened to other tabs from its constructor, and StrictMode's second mount closed that channel | an object built in an initialiser that starts work, disposed by an effect cleanup |
| 342 | Opening a plugin from the app canvas threw a duplicate `edit.undo`: the arriving page's commands were checked against state the leaving page's cleanup had only scheduled to change | a check against rendered state inside a callback that runs between a cleanup and the next render |

## What the first pass checked

| Query | Where | Result |
|---|---|---|
| An effect cleanup disposes an object made outside that effect | Studio (`apps/web/src`, `packages/*/src`): every `dispose`, `close`, `destroy`, `terminate`, `stop` and `unsubscribe` call | 24 matches, six of them the lock controller's own `stop` and two unrelated `close` calls (a window, a dialog). Of the effect cleanups, all but two dispose what the same effect made (surfaces, Monaco models and editors, the document follower, the validator, CodeMirror's view). The two others survive a second mount: `EditSession.dispose` only clears debounce timers and `attach` adds the listeners again; `HoverIntent.dispose` only cancels its pending timer |
| An object made in a `useState`, `useRef` or `useMemo` initialiser starts work | Studio | 11 sites. Only the lock controller started work in its constructor (row 339, fixed). `UndoManager`, `RouteCache`, `PxlPreview`, `GestureTracker`, `HoverIntent`, `Compartment` and the `LanguageBridge` factories start nothing until called; the latency meter only reads the clock |
| Listeners, intervals, workers and channels opened more often than closed | Studio | The counts differ only where the opener hands back its own stop (the worker ticker terminates its worker; the tab channel closes its listener's channel and its one-shot sender) or where the listener lives as long as its element (a canvas's context-loss listeners) |
| `go` statements without a way to stop them | Server and CLI (`backend/`), 37 sites outside tests | Each ends on a context, a stop channel or the connection it serves, and is waited for by a `WaitGroup` or a done channel where its owner shuts down (permission bus, licence watch, scheduler, dev-session dispatcher and sockets, egress and git proxies). The dev session's `welcome` runs for the hub's lifetime on purpose (`//nolint:contextcheck`, commented) |
| Subscriptions and timers never cancelled | Runtime (`packages/*/lib`) | The uncancelled `listen` calls are Riverpod's `ref.listen`, which the ref releases with itself; isolate ports are closed by their workers |
