<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# The continuity file, version 1

From this file and this text alone another system pays customers their money (`RCV-016`).

## What you need

1. The file.
2. The public signing key that is valid now (Ed25519, 32 bytes) and its name.
3. The file key (32 bytes), which the custodians put together.
4. The name of the cell and, if you know it, the time before which a file is too old.

## Bytes

The file is three parts, one after the other.

| Part | Content |
|---|---|
| Header | Six lines of ASCII, each `name value` and ended by byte `0x0A`, in this order: `wallet-continuity 1`, `cell <name>`, `made <time in ms since 1970-01-01 UTC>`, `kid <name of the signing key>`, `length <bytes of the sealed content>`, `nonce <24 hex digits>`. A value holds only letters, digits, `-` and `_` |
| Sealed content | `length` bytes: AES-256-GCM of the content under the file key, with the nonce of the header; the associated data are the first five header lines with their `0x0A`, without the `nonce` line, and the 16 byte tag at the end |
| Signature | 64 bytes: Ed25519 over everything before it |

Refuse the file if the length does not fit, if `kid` is not the present key, if the signature does not verify, if the cell is another one, or if `made` is too early.

## Content

ASCII lines, each ended by `0x0A`, fields divided by one space. Money is a whole number of minor units of the currency. A number has no leading zero and no `+`.

| Line | Meaning |
|---|---|
| `wallet <account> <owner> <currency> <balance>` | One wallet: its account, the owner's reference, the currency and the balance. A negative balance is owed by the owner |
| `move <movement> <time ms> <in or out> <amount> <type>` | One movement of the wallet line above it, of the 90 days before `made` |
| `total <currency> <wallets> <sum>` | After the last wallet, one line for each currency: how many wallets, and the sum of their balances |
| `end <lines>` | The last line: the number of lines before it |

An account occurs once. The file is complete only if the last line is `end` with the right number, and if the wallet lines give exactly the totals. Any other line refuses the file.

## Paying

Pay each wallet with a balance above zero to the owner that it names. Record that the cell has been paid before the first payment, and refuse to pay the same cell again. The reader in `main.go` does this with one file in a register folder:

```sh
GOWORK=off go run main.go -file continuity -public <hex> -kid <name> -key <file of 32 bytes> -cell <name> -register <folder>
```
