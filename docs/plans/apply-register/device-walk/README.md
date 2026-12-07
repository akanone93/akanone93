# Device walk tooling (Apply Register on a phone)

The scripts the device walk of 2026-12-05/06 used to drive Studio and a real phone (build log rows 350 onwards,
the checklist in `docs/plans/handoff-studio-fixes/all-in-one-build.md` § "Device walk on a phone"). A copy for the
record and the next session: the **working copy** is `D:\personal\go\claude\plux3_cld\driver` (same files plus
`credentials.json` — the virtual WebAuthn key of Studio's account — `chrome-profile/` and `node_modules/`, which
are never committed). Paths in the scripts are this machine's; run them from the working copy.

## What runs where

| Piece | Where | How it was started |
|---|---|---|
| The stack (`make dev`, compose project `plux`, profiles functions) | WSL Ubuntu-24.04 | `wsl/makedev.sh`; rebuild the server after a Go change with `wsl/rebuild-server.sh` |
| `ar-api` (the kit's mock backend, :8090) | WSL | `wsl/arapi.sh` (dies with a WSL restart: start it again) |
| Driver Chrome (Studio signed in, CDP on 127.0.0.1:9333; another app on this machine holds 9222; `DRIVER_CDP` overrides) | Windows | `chrome.exe --remote-debugging-port=9333 --remote-debugging-address=127.0.0.1 --user-data-dir=D:\personal\go\claude\plux3_cld\driver\chrome-profile --ignore-certificate-errors-spki-list=TTi+QXz0k0IhTM9wBN4kLc2A5uCzNjtjgj0tu4WLqqQ=,A0LZ0Y84N1N6YZQfLDKpQQ6INbilnG8lbrkJRlWg9QQ= --no-first-run --no-default-browser-check http://localhost:8081/` (the SPKI list trusts only the dev CA's and server certificate's keys, in this throwaway profile) |
| Studio sign-in | driver Chrome | `node signin.mjs` (seeded dev@plux.localhost; password read from `deploy/compose/.secrets/dev.env`, never printed; the second factor is the virtual key) |
| Phone (Samsung SM-A346E, serial RFCX20TNHNT) | USB | `adb reverse tcp:8080 tcp:8080` (again after every reconnect or WSL restart); keep the screen on (the maintainer set it to stay awake) |
| Plux Dev app | phone | `flutter run --debug --dart-define-from-file=dev-defines.json` in `apps/plux_dev` on Windows (Flutter 3.47.0), or `flutter build apk --debug --dart-define-from-file=dev-defines.json` then `adb install -r build/app/outputs/flutter-apk/app-debug.apk` |
| Flutter and Go tests | WSL only | `wsl/ftest.sh`, `wsl/gotest.sh`, `wsl/gotest-pkgs.sh`, `wsl/fcheck.sh` (the plux_flutter native hook passes GCC flags MSVC rejects; WSL has a gcc stand-in for clang in `~/.local/clang-shim`) |
| Studio tests in a worktree | WSL | `wsl/wt-bun.sh <worktree> <test path under studio/>`, `wsl/wt-i18n.sh <worktree> [compile]` (Lingui extract through Bun: WSL has no Node), `wsl/wt-studio-check.sh <worktree> <files>` (Biome, strict catalogue compile, type-check) |
| Commits and push | WSL | `wsl/commit.sh <msg file> <paths>`, `wsl/push.sh` (hooks run; never `--no-verify`) |

Never run Flutter in WSL and on Windows at the same time on the main checkout: they rewrite the same
`.dart_tool/package_config.json`. WSL has 7.8 GB: parallel Flutter suites exhaust it and WSL restarts (the stack,
`ar-api` and `adb reverse` then need restarting).

## Driving

- `DRIVER_MANUAL=1 node run.mjs steps/<step>.mjs [args]` runs one step on the Studio tab with the virtual key
  attached and presses **no** security confirmation (the maintainer presses those). Without `DRIVER_MANUAL=1` the
  driver answers Studio's "Confirm it is you" with the virtual key.
- `steps/canvas.mjs launch` opens a plugin canvas (Studio pushes the draft to joined phones).
- Joining the phone: tap **Apply Register** on the phone; if it asks for a number, `steps/join-find.mjs` reads the
  one Studio shows; `python -I phone.py tapt "Pick NN"`.
- `node walk.mjs <plugin|all> [language] [fromRoute]` opens every page route on the phone through Studio's console
  Device tab and saves `walk/<lang>/<route>.png|.json` (screenshot, visible labels, new device errors).
  Pages with required params cannot be opened from Studio until row 373 lands (the Device tab sends `params: {}`);
  `route-params.json` holds values for them.
- `python -I phone.py dump <name> | tap x y | tapt "<text>" | key <code>` reads and drives the phone over adb.
- `hold-key.mjs [minutes] [url]` and `stepup-relay.mjs` attach the virtual key and open step-up pages for the
  maintainer to confirm (CLI step-ups: one per command, at https://localhost:8080/stepup?request=…).

## Results kept here

- The walk's per-page screenshots and JSON stay in the working copy (`driver/walk/`), never in the repo: the phone was in use during the walk and some captures hold personal content.
- `page-risks.md` — the draft scanned for what breaks on the device; `routes.json`, `route-params.json|md`.
- `decisions.md` — the option sheets of rows 352, 360 and 370.
