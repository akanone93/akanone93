-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH made AS MATERIALIZED (
    SELECT word, day, version, fresh FROM wallet.prove($1, $2::text::date, $3, $4, $5, $6, $7, $8, $9)
)
SELECT m.word, m.day, m.version, m.fresh FROM made AS m
