# CR-0012 Session, secret input and request key as functions of the runtime

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-23 |
| State | open |
| Needed before | Sign-in in the wallet system (package W3-01) |

**Additional, optional functions.** Everything that exists today stays and remains the default. Each function is switched on and set by the configuration of the application. The platform does not know what it is used for. The whole picture is in [ADR W-0019](../../wallet/docs/adr/w-0019-functions-of-the-platform.md) of the wallet system.

## Need

The wallet system will have no package of its own in the app. Three functions that it needs are useful for every application with accounts and are therefore asked of the platform's Flutter package.

## Proposal

1. **Request key.** A second key for each app in secure hardware (P-256), beside the confirmation key. It needs no prompt. If it is switched on, then the runtime adds a pass to every call of the application: session token, operation, SHA-256 of the content, time, 16 random bytes, and the signature over them. Public key, thumbprint and hardware proof are readable, so that the application can register it. This is in addition to DPoP, which protects the calls to the platform.
2. **Session of the application.** The application names its operations for start, renewal and end. The runtime takes the opaque token from their answers, keeps it encrypted under a hardware key, adds it to each call, renews it before its end, and gives it to no plugin. A plugin sees only: signed in or not, role, and the attributes that the application gives for rollout. At the end of a session, a change of person or a change of role the runtime clears state, cache and stored data of all plugins before the next page appears.
3. **Secret input.** A component `SecretInput` and a whole page of the same kind. Drawn natively, with an own keypad (order of the keys can be mixed), protected against pictures, recordings, overlays and foreign keyboards. The secret is sealed at once with HPKE to a named public key from the key document of the application (CR-0010, point 4), together with a purpose and the hash of what it is for: a confirmed content, a session, or another envelope (new and present secret). The plugin gets only the envelope. The secret never reaches Dart memory, state, logs or the clipboard.
4. All three can be used alone or together. Without configuration nothing changes; the present auth delegate stays.
5. Titles, hints and errors of the component come from the plugin's translations.

## Not asked

No PIN rules, no accounts, no recovery. Sign-in pages are ordinary plugin pages of the application.

## Until then

The wallet system builds against a simulator of the runtime.

## Acceptance

A test application signs in with a six-digit secret, renews its session, changes the role and signs out, without own native code. A search of state, logs, traffic, clipboard and Dart memory finds the secret nowhere. An envelope for one content is refused for another. A call without a valid pass can be told from one with it by the application alone.

## Decisions

Points that need the maintainer. The receiver asks in its own conversation and may add more.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|
| D1 | Does the runtime get these three functions, switched off by default? | Yes | | |
| D2 | Does the request key stand beside DPoP, instead of using the DPoP key? | Yes: one key, one purpose; the platform checks DPoP, the application checks the pass | | |
| D3 | In which phase is it built? | Together with CR-0010: sign-in in the app waits for both | | |

## Delivered

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-23 | wallet | Written after decisions of the maintainer: no package of the wallet system in the app |
