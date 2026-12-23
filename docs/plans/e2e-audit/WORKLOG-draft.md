<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Draft hand-off note for docs/WORKLOG.md

- 2026-12-23 (End-to-end audit of Studio, server and device; details in [README.md](README.md) and [findings.md](findings.md)) —
  **179 findings: 141 fixed, 12 need the maintainer's decision, 24 open, 1 withdrawn.** *Tested:* 20 apps built in Studio,
  covering the 208 widgets and 57 of the 58 actions (`emitEvent` is in no app); the data, navigation, native interop,
  identity, delivery and operations areas. *Device (Dev app on a Linux desktop, no phone):* 14 of the 20 apps passed, 2 ran
  in part (sign-up, bank), 3 are installed but not toured (magazine, meditation, functions), 1 cannot be released (native,
  E-A-x3-02). A widget or action counts as passed when an app that holds it passed; not every one was looked at.
  *Found and fixed:* among others, Studio could not author many things the schema and runtime support (state entries,
  bindings, timelines, guard flows, tabbed shells, data source configuration), a kill switch acted only at the app's next
  start, and a staged rollout plan was ignored. Fixes name their finding in the commit; findings.md lists the commits (one fix was not merged yet).
  *Verified:* each entry in findings.md was reproduced, or says that it was only read in the code; most fixes carry a test
  seen failing before the change, as their entries say. Security findings that are not fixed yet were given to the
  maintainer directly.
  *Not verified:* Studio's end-to-end suite, the coverage gates, `make check`, and anything on a phone; the server and
  canvas performance benchmarks did not run (machine too loaded); backup was not restored.
  *Next:* the decisions in the matrix (README.md, "Decisions for the maintainer"); the open findings; the gaps of the
  matrix, first deep links, guards and unknown routes in a Studio-built app, the outbox, device functions and
  navigation between plugins; rerun the onDispose and GraphQL import fixes on a device; tour the three installed apps.
