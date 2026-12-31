<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# ADR-0157: Mini apps run in a runtime of their own

- Status: accepted
- Date: 2026-12-31
- Requirements: `HST-020`, `SEC-080`, `SYN-060`; request CR-0008 (maintainer's yes, 2026-12-31)

## Context

One host app runs apps of several partners. Each has its own bundles, state, storage, theme and grants, and must not read
another's, also when it is hostile. The host offers functions of its own choice, such as asking for a consent, and Plux
must carry them without knowing what they do.

The runtime could load a partner's bundle as one more plugin. A plugin shares the app's state, bus, session, keys,
control document and trust in the signing keys, so every one of these would need a new border.

## Decision

1. **A runtime for each mini app.** `PluxMiniApp.open` starts a second runtime with its own container, sync isolate,
   server, signing keys, pins, device identity and folder (`<storage>/mini-apps/<app ID>`). Nothing is filtered, because
   nothing is shared. The identifier is an identifier and never a path, is not the host's, and runs once at a time; the
   comparison ignores case, since some file systems do.
2. **Nothing of the host by default.** The host's session, tokens, native actions, routes, slots, consent and user are not
   passed on. The device APIs are those the host names in `capabilities`, none otherwise.
3. **Host functions.** `PluxHostFunction` has a schema for input and output, a permission and a rate. A document calls it
   with the existing `callNative` step. Every call goes through one gate in this order: known name, rate, input, the host's
   `allows`, the host's code, output. A refused call never reaches the host's code, and wrong calls count towards the
   rate. An answer that breaks its schema is withheld, so a mistake of the host does not leak.
4. **A small schema language.** Only keywords that the runtime checks are accepted; any other is refused when the function
   is made. A property that the schema does not name is refused too.
5. **The frame.** The host's frame shows the name and a close button. The mini app draws in a navigator, overlay and
   messenger of its own below it, clipped. The three places of the runtime that used the app's outermost layer ask
   `PluxContained` first. A page of the host opens on the host's navigator, above the frame, and names the caller.
6. **Stop.** The plugin kill switch of the host's app takes the mini app's identifier as its target. It ends the mini app
   with the pages it opened and refuses the next start. The control document is read at least every 60 seconds.
7. **User.** The host computes the user ID for each mini app. Plux gives no default, because a stable ID of its own would
   let partners compare their users.

## Consequences

- A mini app costs an isolate and its stores while it runs. That is the price of a border that needs no list of exceptions.
- All mini apps share the process of the host. Documents are data and run no code of the partner, which is why this
  border is enough; a partner's native code is never loaded.
- Analytics, crash reports and the audit of a mini app go to its own server, not to the host's.
- Stored data stays after closing. The host removes it with `PluxMiniApp.erase`.
- A mini app of web pages needs a web view with its own storage; [p16.md](../plans/p16.md) M4 holds it.
