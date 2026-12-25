-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT k.request_id, k.party_id, k.stage
    FROM consent.take_deletions($1, $2) AS k)
SELECT d.request_id, d.party_id, d.stage FROM done AS d
