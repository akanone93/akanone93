<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# C2 — Security

Category C2 of the [systematic audit](README.md). State: **next**, after [C1](api-calls.md).

**Next:** start from the questions under C2 in the README. Two existing tests already answer two of them and are the
baseline, not repeated here: every RPC has an authorisation entry and is called with and without its permission
(`backend/internal/api/authz_matrix_integration_test.go`, `TestEveryRPCHasAnAuthorisationEntry`,
`TestAuthorisationMatrix_QA_008`), and every tenant table has forced row-level security with its policy
(`backend/internal/storage/db_integration_test.go`, `TestEveryTenantTableIsProtected`). Known on 2026-11-29:
GO-2026-6859 (Go 1.27.3's `net/http`, fixed in 1.27.4) and the scheduled secret scan's fixtures under the squash
commit `5dbc83a7`, both left to the maintainer with CI; AUD-API-01 (the address limit counts signed-in calls).
