# The USSD simulator

`plux ussd simulate` compiles the project in the working directory (or `-C dir`) and dials it on a simulated operator. The data are the documents' mocks; no server is needed (`CLI-009`).

The command line, the script format and the comparison of screens are in place. The part that runs a session, the text executor, is not linked into the command yet: until it is, the command compiles the project and then stops with exit code 1.

```bash
plux ussd simulate                                  # asks for the number to dial and each reply
plux ussd simulate --dial '*847#' --locale am
plux ussd simulate --script balance.json --json     # for CI
```

| Flag | Meaning |
|---|---|
| `--profile` | The operator profile to imitate (default `simulator`); an unknown one is `PLX-9500`. |
| `--locale` | The person's language. |
| `--dial` | What to dial. |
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

The command exits with 1 and `PLX-9502` when a screen differs or the session ends before the last step. With `--json` it prints `{"ok", "profile", "error", "screens": [{"reply", "text", "end", "expected"}]}`, where `expected` appears on the screen that differed.
