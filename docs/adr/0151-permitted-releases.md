# 0151. An application can permit plugin releases itself

- **Status:** Accepted
- **Date:** 2026-12-31
- **Requirements:** SEC-036, SEC-050, SEC-051, REL-006

## Context and problem

Every release is signed by the keys of the Plux server (ADR-0004). Whoever holds them can bring new plugin code onto
every phone. An application at the highest level wants to have the last word on the code that handles its content
(request CR-0010, point 8).

## Considered options

1. A list signed by a root of the application, which the runtime checks before it installs a release
2. A second signature on each bundle
3. The application refuses calls of a release it does not know, by the digest in each call (ADR-0150)

## Decision

Chosen option: **Option 1**. Option 3 stays possible beside it and needs nothing new.

```
list    = compact JWS, header { alg: "ES256", kid: <root>, typ: "<label>-releases" }, low s
payload = canonical JSON { cell, end, env, number, releases }
releases = [ "<plugin key> <SHA-256 of the bundle, hex>", … ]
```

`end` is an instant in milliseconds and `number` a whole number that only goes up, both as text; the roots are those of
the key document. `PluxConfig.application.permittedReleases` names the upstream and the path of the list.

- The runtime fetches the list for each new release, after the manifest is verified and before a download. Every plugin
  bundle of the release must stand on it. The app bundle holds no code of a plugin and is not listed.
- If the list cannot be had, is refused, or does not hold a bundle, the device keeps the release it has and reports
  PLX-6079. The next sync asks again.
- The release that is built into the app came with the app itself and is not checked. A release that is installed is not
  checked again: to take one back there is the forced rollback, and the application can refuse its calls by the digest.

## Consequences

- **Positive:** the keys of the Plux server alone no longer bring code onto a phone.
- **Negative:** each release needs a step of the application, and an application that does not answer holds back new
  releases, corrections too.

## Options in detail

### Option 2

It would change the bundle and manifest formats and the publishing of everyone for a function that few switch on.
