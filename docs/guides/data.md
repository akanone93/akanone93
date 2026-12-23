<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Data Guide

How a Plux plugin talks to its backend: REST and GraphQL sources bound to widgets,
mutations, live streams, and mutations that wait for the network. The examples are the
reference apps' documents,
[`plux_bank`](../../schema/testdata/documents/plux_bank) and
[`plux_express`](../../schema/testdata/documents/plux_express), served in tests by
[`test/refapi`](../../test/refapi/README.md). Every property is in the
[data-sources reference](../reference/data-sources.md). The design is
[ADR-0048](../adr/0048-data-layer.md).

## 1. Base URLs, domains and auth

A source's `baseUrl` names an app variable that every environment sets to an HTTPS URL
(`DAT-003`), so the same release talks to staging and production:

```json
"environments": [{"key": "production", "name": "Production",
  "values": {"apiBaseUrl": "https://api.example.com/bank/v1", "graphUrl": "https://api.example.com/bank", "streamUrl": "https://api.example.com/bank/v1"}}]
```

The plugin declares the domains it calls in `capabilities.networkDomains`, and the app
approves them (`SEC-080`). A request to any other domain is blocked and reported
(`DAT-030`). With `"auth": true`, a request carries the host's token from its
`PluxAuthDelegate`; a `401` refreshes it once and retries (`HST-010`). Secrets never go
into documents: credentials in `headers` are refused at publish.

## 2. Read and bind

A source declares its type, where the value is in the response, and how it pages (`DAT-004`,
`DAT-011`). Plux Express's catalogue:

```json
{"name": "products", "kind": "rest", "type": "list<Product>",
 "config": {"baseUrl": "apiBaseUrl", "path": "/products", "select": "items",
   "pagination": {"style": "cursor", "pageSize": 10, "sizeParam": "limit",
                  "cursorParam": "cursor", "nextCursor": "next", "hasMore": "more"}},
 "mock": [{"id": "p-001", "name": "Product 01", "category": "Fruit", "priceCents": 199}]}
```

`data.products` is `{value, loading, error, hasMore, status}`. A list binds `items` to
`data.products.value ?? []` and `status` to `data.products.status`, and shows its
`loading`, `empty` and `error` slots. Its `onEndReached` runs `refreshData` with
`"more": true` for the next page. A GraphQL source is the same, with a `query`; Plux Bank
reads its accounts that way. A `DataScope` with `source: "products"` shows its `loading`, `empty`, `error` or `success` slot from that source, empty meaning a null, empty list or empty map value; an explicit `status` or `isEmpty` overrides it.

`cache` keeps responses with `networkOnly`, `cacheFirst`, `networkFirst` or
`staleWhileRevalidate`, a TTL and optional encryption (`DAT-010`). Responses that need auth
are cached only encrypted.

### Images named by data

An image URL is HTTPS on a domain the plugin declares (`SEC-080`). When your API names one
of the app's own images instead, such as a listing's photo answered as `asset:listing-1`,
the plugin lists the images its expressions may choose in `dynamicAssets`, by their key in
`assets/index.json`, as it lists its `dynamicIcons` (`AST-004`):

```json
"dynamicAssets": [{"key": "listing-1"}, {"key": "listing-2"}]
```

An image source whose `url` is `asset:<key>` then shows that image: bind it as
`{"$expr": "{\"url\": item.image}"}` on an `Image`, an avatar or a gallery. The plugin's
bundle carries the listed images (they count against `plugin.assetBytes`). Any other
`asset:` key shows the image's `error` slot, or an empty box of its size, and the runtime
reports it as `PLX-4002`: it is never fetched, and never resolved to an image the plugin
does not list. Only PNG, JPEG, WebP and GIF assets can be listed; a key the asset index
lacks is `PLX-1102`, an SVG or another file `PLX-1131`, and so is an `asset:` source
written literally whose key the plugin does not list. A fixed image is named with
`{"$asset": "<asset-id>"}` as before. Studio's canvas draws a listed image where the
binding's design-time value names it, and the image's placeholder for any other key.

### Media from Plux storage

Video and audio are assets too (`AST-005`, ADR-0122): upload an MP4 video, MP4 audio or an
MP3 in Studio's **Assets**, and Plux keeps it in its own storage, typed from its bytes and
stripped of metadata. A video or audio file is **delivered on demand**: no sync downloads it.
The first time a widget shows it, the device fetches it from Plux storage, checks it against
the SHA-256 its signed bundle lists before anything reads it, and keeps it, so it is fetched
once; widgets that ask at once share one download. An image, a Lottie or a Rive file goes
with the release unless its entry in `assets/index.json` says `"delivery": "onDemand"` (in
Studio: the asset's details › **Delivery** › **On demand**). A file delivered on demand does
not count against `plugin.assetBytes`, and one that would take the device's store past
`device.diskQuota` is refused and reported (`PLX-3030`).

`VideoPlayer`, `AudioPlayer`, `LottieView` and `RiveView` play such an asset when their
`url` is `asset:<key>` and the plugin lists the key in `dynamicAssets`:

```json
"dynamicAssets": [{"key": "intro"}],
"props": {"url": "asset:intro", "semanticLabel": "Welcome video"}
```

In Studio, the file button beside the widget's **Url** writes both. A key stays listed when you
choose another file, since an expression may still name it.

A literal `asset:` url whose key the plugin does not list, or whose asset the widget does
not play (a video in an `AudioPlayer`), is `PLX-1131`. Not yet fetched and offline, the
player shows its error state and the runtime reports it; a file that does not match its
hash is `PLX-3045` and is never kept. A video plays once it has arrived whole, so keep
clips short; a long video stays on an HTTPS host the plugin declares.

## 3. Write

Mutations are a source's named `operations`, run by `apiCall` with a typed input. Plux
Bank's transfer:

```json
"operations": {"transfer": {"method": "POST", "path": "/transfers", "auth": true,
                            "input": "TransferInput", "output": "TransferResult"}}
```

```json
{"id": "submit", "action": "submitForm", "input": {"form": "transfer"}, "next": "send"},
{"id": "send", "action": "apiCall",
 "input": {"operation": "api.transfer",
           "input": {"fromAccountId": "acct-001",
                     "toIban": {"$expr": "steps.submit.output.toIban"},
                     "amountCents": {"$expr": "int(mul(decimal(steps.submit.output.amount), 100d))"},
                     "reference": {"$expr": "steps.submit.output.reference"}}},
 "onSuccess": "done", "onError": "failed"}
```

`submitForm` validates the form and outputs its values ([forms guide](forms.md)); the
`apiCall` step's output is the typed result. A failure is typed (`network`, `http` with its
`status`, `timeout`, `validation`), so a page can tell a refused login (`401`) from a lost
connection. A step may declare `retry` and an `optimistic` state change
([actions guide](actions.md)).

## 4. Live data

A `websocket` or `sse` source delivers messages instead of one response (`DAT-012`). Plux
Express follows an order:

```json
{"name": "tracking", "kind": "websocket", "type": "Tracking",
 "config": {"baseUrl": "streamUrl", "path": "/orders/{orderId}/track", "params": {"orderId": ""}}}
```

```json
{"id": "track", "action": "subscribe",
 "input": {"stream": "tracking", "params": {"orderId": {"$expr": "params.orderId"}}}}
```

`data.tracking.value` is the latest message, and the source's `onMessage` trigger runs with
each one. A dropped connection reconnects with backoff and resubscribes. The stream closes
with its page, or with `unsubscribe`.

## 5. Work offline

Mark an operation `offlineCapable` when applying it later is safe (`DAT-020`). Plux
Express's courier confirms deliveries that way:

```json
"confirmDelivery": {"method": "POST", "path": "/courier/jobs/{id}/deliveries",
                    "input": "DeliveryInput", "output": "Delivery", "offlineCapable": true}
```

While the host reports the network down (`Plux.setNetworkAvailable(false)`), or when the
call fails with `network` or `timeout`, the mutation is queued in the encrypted outbox and
the step succeeds. When the network returns, the outbox replays it with the same
`Idempotency-Key`, so the server applies it once. The source's `onSynced`, `onSyncFailed`
and `onConflict` triggers let the page reconcile:

```json
"triggers": {"dataSources": {"courier": {"onSynced": {"steps": [
  {"id": "reload", "action": "refreshData", "input": {"source": "courier"}}]}}}}
```

Payments and transfers are not offline work: Plux Bank's transfer stays online.

## 6. Mocks and imports

A source's `mock` is its `success` state; `mocks` adds `empty` and `error` (`DAT-080`).
Tests and development builds select them, and release bundles carry none.
`plux import openapi` and `plux import graphql` write typed sources and operations from a
backend's description, and `plux mock` serves an OpenAPI document's examples for local
work (`DAT-002`, `TST-004`; [CLI](../reference/cli.md)).
