# CR-0010 Sealed calls of data sources and actions

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-22 |
| State | open |
| Needed before | Simpler service plugins (package W3-01). Not blocking: a way without it exists |

**Being rewritten since 2026-12-23** after two decisions of the maintainer (see the announcements in the [README](../README.md)). Nothing should be built from the present text.

## Need

The gateway ends the encryption of the phone's connection and sends a new request to the application. For a moment the content of each call is readable in the platform's server. An application with the highest security level wants its content to be readable only in the app and in its own backend. The platform then carries it without being able to read or change it. This also makes the platform a smaller target: who takes it over finds nothing.

The wallet system can do this today with the custom native action (`ACT-060`), but then data sources with cache, refresh, pages of lists and streams (`DAT-010` to `DAT-012`) cannot be used.

## Proposal

1. A data source or operation can be marked `sealed: true` in the document. The security profile can demand it for all (`requireSealedCalls`).
2. The host registers a **sealing delegate** in the startup registration, beside the auth delegate:

```dart
abstract interface class PluxSealDelegate {
  Future<SealedRequest> seal(PlainRequest request);        // method, path, headers, body
  Future<PlainResponse> open(SealedRequest request, RawResponse response);
  Stream<PlainMessage> openStream(SealedRequest request, Stream<RawMessage> messages);
}
```

3. For a sealed call the runtime gives the request to the delegate, sends only the returned bytes with a fixed content type (`application/vnd.plux.sealed`), and gives the answer back to the delegate before mapping, cache and state. Names of operations and paths are part of the sealed content; the gateway sees only the data source.
4. The gateway passes sealed bodies through unchanged and applies rate, size, device level and assertion as always. Mapping rules that need the content cannot be used with a sealed operation; the compiler says so.
5. Cached answers are stored after opening, encrypted as today.
6. The delegate runs outside the UI isolate or returns a future (layering rule L-7).

## Not asked

No cryptography in the platform beyond the hook. No key management. No change for data sources without the mark.

## Until then

Service plugins call the host package through a custom native action and write the result into the page state.

## Acceptance

A test application seals with a simple test delegate. Its data source works with cache, refresh, paging and a stream. A record of all traffic, logs and traces of the platform's server contains neither path, operation nor content.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
