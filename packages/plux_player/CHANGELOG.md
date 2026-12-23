<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Changelog

## Unreleased

- **`asset:<key>` plays an asset of the release (AST-005, ADR-0122):** `VideoPlayer` and `AudioPlayer` take a url `asset:<key>` naming an asset their plugin lists in `dynamicAssets`; the player plays the stored file the runtime fetched from Plux storage and checked (`NodeContext.assetFile`, the new `asset` callback of `PluxVideoPlayer` and `PluxAudioPlayer`), in place: the store's file is never deleted when the player goes, unlike a downloaded remote source. A key the runtime cannot give shows the error state and fires `onError`.

## 0.5.0

The first release.
