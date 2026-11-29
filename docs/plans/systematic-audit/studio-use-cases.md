<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Studio use cases and action flows: what has been run through

Part of the [systematic audit](README.md), asked for by the maintainer on 2026-11-29: identify the use cases and
action flows of Studio that have not been run through, so that every part of Studio is covered by a use case. State:
**after C2**.

**Next:** list every Studio route and feature (the routes in `studio/apps/web/src/router.tsx` and the feature
modules' routes), the actions each offers, and for each what has run it end to end: the Apply Register walk (§J1–§J6
of the build log), the bug hunts, the e2e specs in `studio/e2e/`, or only unit tests.
