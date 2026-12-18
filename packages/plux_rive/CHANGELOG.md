<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Changelog

## Unreleased

- **A file's default view model instance is bound (ANI-005, build log #503):** `RiveView` binds the default view model instance of a file that has one, or a blank instance of its default view model when none is exported, as Rive's own player does, so what the file binds to it (a counter, a fill) runs; before, those kept their design-time values. A file without a view model plays its inputs alone.
- **`asset:<key>` loads an asset of the release (AST-005, ADR-0122):** `RiveView` takes a url `asset:<key>` naming an asset its plugin lists in `dynamicAssets`, and reads the stored file the runtime fetched from Plux storage and checked (`NodeContext.assetFile`); no request is made for it. A key the runtime cannot give fails the load, which the view reports.

## 0.1.0

The first release: the `PluxRive` native slot, with state machine inputs bound to Plux state.
