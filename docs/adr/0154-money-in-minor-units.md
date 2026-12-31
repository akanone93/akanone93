# 0154. A data source says how its server writes money

- **Status:** Accepted
- **Date:** 2026-12-31
- **Requirements:** DAT-004, DAT-005, PXL-005

## Context and problem

PXL reads money as a decimal amount with its currency. Payment servers mostly count the smallest unit as a whole number;
the first application does, with the members `currencyCode` and `minorUnits`. A page that converts by itself has to know
the places of every currency, and a mistake is a factor of ten or a hundred.

## Considered options

1. The data source names the form, and the runtimes convert
2. The runtimes accept both forms wherever money is read
3. Functions of PXL that convert, called by each page

## Decision

Chosen option: **Option 1**. `money: "minorUnits"` of a data source holds for its answers and its requests:

```
{ "currencyCode": "EUR", "minorUnits": "1250" }     is 12.50 EUR
```

- The count is text, or in an answer also a whole number: no sign but a minus, no leading zero, at most 18 digits.
- The places come from the ISO 4217 table of PXL (0 to 4), never from the server.
- An amount that has more places than its currency is refused before it is sent. Nothing is rounded.
- Exactly one form is read. A server that suddenly sends the other is an error and not a wrong amount.
- A source with a `transaction` cannot use it: the summary that the person signs shows the decimal amount.

The vectors of `schema/testdata/data/minor_units.json` hold the Go and the Dart runtime together.

## Consequences

- **Positive:** pages work with money as before, and no page converts.
- **Negative:** a release with the setting needs runtime 0.7 (`data.money`).

## Options in detail

### Option 2

An object could hold both forms with different amounts, and the request would still need a setting.

### Option 3

Every page would have to remember it, and a forgotten call would compile.
