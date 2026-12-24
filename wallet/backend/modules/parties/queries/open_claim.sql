-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f.outcome, f.holder, f.claim_state, f.deadline
    FROM party.open_claim($1, $2, $3, $4) AS f
)
SELECT d.outcome, d.holder, d.claim_state, d.deadline FROM done AS d
