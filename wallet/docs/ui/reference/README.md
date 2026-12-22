# Reference of the Portals

Working source of every part named in [portal-ui-extensions.md](../portal-ui-extensions.md), sample pages with invented data, and the checks that prove them. The folder is the first version of `wallet/portal/kit`; the work package of the kit moves the parts there and keeps the samples and checks as its tests.

| Path | Content |
|---|---|
| `assemble.mjs` | Builds a complete project: the files printed in the [standard](../portal-ui-standard.md), the parts of this folder, the sample. It stops if the standard no longer fits |
| `src/ui/`, `src/app/` | The parts |
| `src/demo/` | The sample. Names, numbers and amounts are invented |
| `checks/` | The checks of [portal-ui-extensions.md](../portal-ui-extensions.md) §16.1 |
| `pictures/` | Pages of the sample as pictures |

## Use

```bash
node wallet/docs/ui/reference/assemble.mjs /tmp/portal-reference
```

```bash
cd /tmp/portal-reference && npm install && npm run check && npm run build
```

`npm run build` writes one file, `dist/reference.html`, that opens in a browser without a server. The checks need the strict build and Playwright with a browser:

```bash
npm run strict && for c in widths axe policy states list; do node checks/$c.cjs; done
```

`node wallet/docs/ui/reference/checks/words.mjs` compares the words of all states with the module files. It needs no build.

The sample shows form and behaviour. Which pages exist, what they show and who may use them stands in [operations-portal.md](../operations-portal.md) and [business-portal.md](../business-portal.md).

## Pages

| Today | Queue |
|---|---|
| ![Today: proof line, business day, figures](pictures/today.png) | ![Queue with one case, its surroundings and the decision](pictures/queue.png) |

| Movement | Signing |
|---|---|
| ![One movement with its road, proofs and journal](pictures/movement.png) | ![Content of a change, its fingerprint and the touch of the key](pictures/signing.png) |

| Customer | Ledger |
|---|---|
| ![Customer with masked values](pictures/customer.png) | ![Accounts with debit and credit balances](pictures/ledger.png) |

| Business portal | Asking the phone |
|---|---|
| ![Overview of a company](pictures/business.png) | ![What the phone has to show, and the time left](pictures/asking.png) |

| Safety console | Damage report |
|---|---|
| ![Service level, findings, exits](pictures/safety.png) | ![Parts of the system over time after an attack](pictures/report.png) |

| Four pages at 390 px |
|---|
| ![Today, queue, movement and a company's approvals on a phone](pictures/phone.png) |
