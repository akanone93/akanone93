-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH held AS MATERIALIZED (SELECT c.party_id, c.account_id, c.agreement_id, c.suspended,
    c.ended_at IS NOT NULL AS ended FROM settlement.lock_counterparty($1, $2) AS c)
SELECT h.party_id, h.account_id, h.agreement_id, h.suspended, h.ended FROM held AS h
