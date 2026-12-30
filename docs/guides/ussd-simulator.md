# The USSD simulator

`plux ussd simulate` compiles the project in the working directory (or `-C dir`) and dials it on a simulated operator. No server is needed (`CLI-009`). The session runs on the engine, the executor and the renderer that answer real sessions, so a screen here is the screen a person gets.

What is simulated is the world around the session:

- A data source shows its design-time value (`mock`), an operation succeeds without a result, and no API is called. A source without a `mock` fails, as an API that does not answer does.
- Every PIN is right. SMS, analytics and exports do nothing.
- What the app stores is kept in memory until the session ends.
- Functions do not run; an action that calls one takes its error branch.

An element that USSD cannot run is left out and does not stop the session, although a release with it does not compile. When something goes wrong in a step, its error codes are printed on stderr as `problems:`.

Studio plays the same sessions beside the canvas.

```bash
plux ussd simulate                                  # asks for the number to dial and each reply
plux ussd simulate --dial '*847#' --locale am
plux ussd simulate --script balance.json --json     # for CI
plux ussd simulate --app 0198… --environment production --release 12 --script balance.json
```

With `--app` the server plays the app instead of the working directory: the release `--release`, or the draft without it. Data comes from the documents' design-time values there too, so nothing is called and no customer is involved. It needs `plux login` and the permission `ussd.simulate`. A script that passed on the project can so be run again on the release that was approved.

| Flag | Meaning |
|---|---|
| `--app` | The app of the server to play (default the one of `plux.json`, when `--release` or `--environment` is given). |
| `--environment` | The key of its environment (default `development`). |
| `--release` | The number of the release to play. Without it the draft is played. |
| `--profile` | The operator profile to imitate (default `simulator`); an unknown one is `PLX-9500`. |
| `--locale` | The person's language. |
| `--dial` | What to dial. The digits after the short code choose from the first screens: `*847*1*2#`. |
| `--script` | Replies and expected screens, below. |
| `--json` | The screens and the outcome as JSON. |

A reply to a screen that asks for a secret, such as a PIN, is not echoed in a terminal and is printed as `****`.

## Scripts

```json
{
  "dial": "*847#",
  "expect": "1 Balance\n2 Send money",
  "steps": [
    { "reply": "1", "expect": "Enter your PIN" },
    { "reply": "1234" }
  ]
}
```

`dial` is required; `--dial` overrides it. `expect` is the whole text of a screen, the first one at the top level and the one after each reply in `steps`; without it the screen is not checked. A script is a test file: put only test PINs in it.

The command exits with 1 and `PLX-9502` when a screen differs or the session ends before the last step. With `--json` it prints `{"ok", "profile", "error", "screens": [{"reply", "text", "end", "expected", "problems"}]}`, where `expected` appears on the screen that differed and `problems` holds the error codes of a step that had any.
