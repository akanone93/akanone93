-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH held AS MATERIALIZED (
    SELECT l.party_id, l.asks FROM payment.lock_program($1, $2::text::date, $3, $4, $5) AS l
) SELECT h.party_id, h.asks FROM held AS h
