<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Draft hand-off note for docs/WORKLOG.md

- 2026-12-23 (End-to-end audit of Studio, server and device; details in [README.md](README.md) and [findings.md](findings.md)) —
  **194 findings: 167 fixed, 18 need the maintainer's decision, 8 open, 1 withdrawn.** *Tested:* 20 apps built in Studio,
  covering the 208 widgets and 57 of the 58 actions (`emitEvent`, which runs only inside a component, is in no app); every
  option of every property in the properties panel; the data, navigation, native interop, identity, delivery and operations
  areas. *Device (installed apps and the Dev app on a Linux desktop, no phone):* 18 of the 20 apps passed, the bank ran up to
  its secure screen, and the native app cannot be released (E-A-x3-02); its host app ran with another plugin. Signed
  releases, deltas, a rollout from 50 % to 100 %, rollback, the kill switch, an offline start and a message queued offline
  worked on devices. These runs reach 42 % of the runtime packages' lines. A widget or action counts as passed when an app
  that holds it passed; not every one was looked at. *Found and fixed:* among others, Studio could not author many things the
  schema and runtime support (state entries, bindings, timelines, guard flows, tabbed shells, data source configuration, line
  breaks in a text), a text field bound to state lost its text while it was typed in, a kill switch acted only at the app's
  next start, and a staged rollout plan was ignored. Fixes name their finding in the commit; findings.md lists the commits.
  *Verified:* each entry in findings.md was reproduced, or says that it was only read in the code; most fixes carry a test
  seen failing before the change, as their entries say. Security findings that are not fixed yet were given to the maintainer
  directly. *Not verified:* Studio's end-to-end suite, the coverage gates, `make check`, and anything on a phone; server
  benchmarks ran only in part, on a shared and loaded machine, so they prove nothing about the budgets; no backup was restored; nine pictures of `plux_components` differ by one
  row of pixels on this machine, before and after the changes. *Next:* the decisions in the matrix (README.md, "Decisions for
  the maintainer"); the open findings; the checks that need a phone (attestation, camera, biometrics, sharing, secure screens,
  permissions, app links); page functions on the device, confidential releases and quotas.
