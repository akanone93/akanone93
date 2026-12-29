-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
WITH done AS MATERIALIZED (
    SELECT outcome, movement_id
    FROM movement.receive_payment($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
)
SELECT d.outcome, d.movement_id FROM done AS d
