<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Changelog

## Unreleased

- **`asset:<key>` loads an asset of the release (AST-005, ADR-0122):** `LottieView` takes a url `asset:<key>` naming an asset its plugin lists in `dynamicAssets`, and reads the stored file the runtime fetched from Plux storage and checked (`NodeContext.assetFile`); no request is made for it. A key the runtime cannot give shows nothing, as a refused remote file does.

## 0.1.0

The first release: the `PluxLottie` native slot playing Lottie and dotLottie animations.
