<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0120. `plux_flutter` bundles the Cupertino icon font through `cupertino_icons`

- **Status:** Accepted (maintainer, 2026-12-15: option A of build log row 426)
- **Date:** 2026-12-15
- **Requirements:** `RT-060`, `RT-061`, `WGT-002`

## Context and problem

On the phone walk (2026-12-09) the Cupertino-style pages `cl-welcome` and `cl-queue` drew a CJK character
before "Back" where the navigation bar's chevron belongs. Flutter's Cupertino widgets draw their icons as
glyphs of `CupertinoIcons`, whose font is shipped by the `cupertino_icons` package, not by the Flutter SDK.
A host app has the font only if it depends on that package (`flutter create` adds it to a new app's
`pubspec.yaml`). No Plux package and not the Dev app depended on it, so the glyph code point fell to a system
font. Any host without the dependency shows the same.

## Decision drivers

- A Cupertino page must look right in every host, with no extra step in the host's setup.
- Dependencies of `plux_flutter` ship inside every host app (`packages/AGENTS.md`), so each needs a reason, a
  licence the policy accepts and a measured cost (`RT-061`).
- Plux draws Cupertino widgets from the generated builders; the runtime does not own the nav bar's internals.

## Considered options

1. **A.** `plux_flutter` depends on `cupertino_icons`.
2. **B.** The runtime draws the back chevron itself from the app's icon set (a Material back icon in Cupertino
   navigation bars).
3. **C.** Tell hosts to add `cupertino_icons`, and add it to the Dev app only.

## Decision

Chosen option: **A**, because it fixes the cause for every host at once and keeps Flutter's own Cupertino
widgets, with their layout, semantics and animations, unchanged.

## Consequences

- **Positive:** every Cupertino widget that draws a `CupertinoIcons` glyph (back chevron, disclosure arrows,
  search and clear icons) is right in every host. No host step is needed.
- **Negative:** one more dependency of `plux_flutter`: `cupertino_icons` 2.0.0, publisher flutter.dev, MIT, no
  transitive packages, one font file of about 250 KB. It is declared with a caret range, as the other
  packages are (`dependencies.md` §1); the lockfile fixes the version. The font enters every host's asset
  bundle, which the size job (`RT-061`) measures.
- **Follow-up:** `cupertino_icons` is on the allowlist and in `allow-dependencies-licenses` of `ci.yml`
  (pub.dev reports its licence in a form the review cannot validate; checked against its `LICENSE` file). A
  test (`test/render/cupertino_icon_font_test.dart`) asserts that the font asset is bundled for a host of
  `plux_flutter` and that the Cupertino back button names it.

## Options in detail

### Option A

Adds the dependency above. It is the package Flutter's own documentation names for these icons, and
`cupertino_ui` already refers to its font family. Cost: the size and the dependency, both small.

### Option B

A Material back icon in Cupertino bars, or a chevron drawn by the runtime, would need a replacement of Flutter's
`CupertinoNavigationBar` leading widget and would still leave every other `CupertinoIcons` glyph (list
disclosure, search field, picker icons) broken. It also makes a Cupertino page look like neither platform.
Rejected.

### Option C

Leaves the defect in every host that does not read the instructions, and a page would look different on a
device and in a host that followed them. Rejected.
