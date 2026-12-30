-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f.id, f.kind, f.from_ref, f.to_ref, f.reason FROM party.end_for_party($1, $2, $3) AS f
)
SELECT d.id, d.kind, d.from_ref, d.to_ref, d.reason FROM done AS d
LIMIT 1000
