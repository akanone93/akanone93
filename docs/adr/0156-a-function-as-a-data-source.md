<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# ADR-0156: A function as a data source

- Status: accepted
- Date: 2026-12-31
- Requirements: `DAT-001`, `DAT-004`, `DAT-010`, `FN-012`, `FN-020`, `BND-008`

## Context

`DAT-001` names Plux Functions among the kinds of a data source. The document schema and the bundle had the kind
`function`, and the text runtime of USSD and SMS loaded it, but the compiler checked nothing and the app's runtime
answered `PLX-5108`. A page had to call the function in a graph and keep the output in state.

## Decision

1. `config.function` names a function that the plugin holds a grant for, by its name or alias, and `config.params` is its
   input. This is what the text runtime already reads, so one document has one meaning on every channel.
2. `select`, `responseType`, `transform`, `cache` and `mocks` mean what they mean for a REST source. Every other property
   is refused: a function has no path, header or operation. What is kept rests encrypted, because the compiler cannot
   know whether a function's output is about the user.
3. A source loads by itself, whenever a page shows it. So a function that asks for a confirmation (`sca`) is refused at
   compile time, and on the device too, and a load carries no idempotency key. A function that changes something belongs
   in `invokeFunction`.
4. The call goes the way of `invokeFunction`: the grant is resolved against the active release, a device function runs in
   the optional engine, a server function through `FunctionService.Invoke` with the device's proof. The kill switch of a
   data source applies.
5. A bundle with such a source requires `data.function.v1`, first in runtime 0.7.0.

## Consequences

The app itself holds no grants, so only a plugin or its pages can declare such a source. The compiler cannot see whether
a function changes something: the documentation says it, and a load is never repeated by the runtime on its own.
