<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Assignment vectors

Which bucket, flag value and experiment variant a subject gets (`REL-050`, `REL-051`, `ABT-002`,
`ABT-004`, `ABT-006`). The device runtime and the text channels of the server (`CHN-023`) run the
same files, so that a person sees the same variant in the app and on a text channel.

| File | Contents |
|---|---|
| `buckets.json` | the bucket of a subject under a salt |
| `rules.json` | targeting rules on one set of facts, which the other files use too |
| `variants.json` | the variant of twelve subjects in each experiment; `null` is outside the experiment |
| `flags.json` | the value of a flag, as JSON text; `null` is a flag that cannot be used |

Rules, flags and experiments are written as the control document has them on the server
(`backend/internal/controldoc`): the operands of a condition are texts with a `valueType`.

Runners: `backend/internal/textrt/assign/assign_test.go` and
`packages/plux_flutter/test/experiments/assign_vectors_test.dart`.
