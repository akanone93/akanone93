<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0122. Media assets come from Plux storage, fetched when shown

- **Status:** Accepted (maintainer, 2026-12-16, build log rows 428 and 446: "use our storage system, and show the video
  on demand … lets do the same for the rest")
- **Date:** 2026-12-16
- **Requirements:** `AST-005` (new), `AST-001`, `AST-004`, `SRV-060`, `SEC-052`, `SYN-010`

## Context and problem

Apply Register's media — the clinic's welcome video and its audio instructions, relief's confetti animation and goal
meter, the floor plans and other photos — pointed at an HTTPS host that does not exist, and the walk found every one
broken (build log rows 428 and 446). Two things stood in the way of keeping media in Plux itself:

- the asset store accepts images, fonts, Lottie and Rive, but no video or audio (`SRV-060`, ADR-0027);
- every asset of a release is downloaded with it at sync (`AST-001`), so a video kept as an asset would be downloaded
  by every device at every release, whether or not anyone opens its page;
- the media widgets (`VideoPlayer`, `AudioPlayer`, `LottieView`, `RiveView`) take only an HTTPS URL on a declared
  domain.

How does an app keep its media in Plux storage without paying for it at every sync?

## Decision drivers

- One source of media: the server's object storage, which already serves asset files by hash.
- Nothing unverified is read on the device: a file is checked against the SHA-256 its signed bundle lists before use
  (`SEC-052`), as a synced asset is.
- A sync stays as small as it is: media a device never shows is never downloaded.
- One way to name media in content: the `asset:<key>` URL of declared assets (`AST-004`, ADR of row 456).

## Considered options

1. **Assets delivered on demand** from Plux storage, by hash, verified, cached.
2. **A media host** serving HTTPS URLs on a declared domain (row 428's first option) — an outside service to run.
3. **Bundle all media** with the release — every sync carries every video.
4. **Stream with chunk hashes** — playback before the whole file arrives; a larger format change, for long videos.

## Decision

Chosen option: **1**.

- **Video and audio are assets.** An upload is typed from its bytes as MP4 video (`video/mp4`), MP4 audio
  (`audio/mp4`) or MP3 (`audio/mpeg`); its metadata is removed — an MP4's `udta` and `meta` boxes become `free` boxes of
  the same size, so no sample offset moves; an MP3 loses its ID3 tags — and it is deduplicated by hash and held to
  `asset.fileSize`, as any asset (`SRV-060`).
- **Delivery.** An asset is delivered with the release, as today, or **on demand**. Video and audio are always on
  demand; an image, Lottie or Rive asset is when its index entry says `"delivery": "onDemand"`. The bundle's asset table
  marks it (`Asset.on_demand`, additive).
- **Sync.** A sync downloads no on-demand file, and a release is complete without them.
- **Shown.** When a widget shows an on-demand asset, the runtime downloads its file from the endpoint a sync uses
  (`/v1/objects/assets/<hh>/<hash>`; [ADR-0117](0117-dev-session-assets-by-hash.md) says to whom it is served), checks it against the SHA-256 the signed bundle lists before anything reads it,
  and keeps it in the asset store, so it is fetched once; widgets asking at once share one download. Not yet fetched
  and offline, the widget shows its error state and the runtime reports it.
- **Naming.** The media widgets take `url: "asset:<key>"` for an asset their plugin lists in `dynamicAssets`, which now
  admits video, audio, Lottie and Rive assets beside images; an HTTPS URL works as before.

## Consequences

- An app's media lives in Plux: uploaded in Studio, versioned with the draft, served by the server's storage.
- A video plays once it has arrived whole: verification needs the whole file. That suits short clips; a long video
  stays on an HTTPS host (`url`), until option 4 is needed.
- The asset store on the device holds fetched media like other assets, within the store's quota; a release that no
  longer lists a file lets it be collected.
- The `asset:` URL and `dynamicAssets` keep one rule for every kind of media: content names only what its plugin
  declared, and the device fetches only what the signed bundle lists.
