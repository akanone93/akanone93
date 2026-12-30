-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f.party_id, f.type, f.event FROM party.advance_documents($1) AS f
)
SELECT d.party_id, d.type, d.event FROM done AS d
LIMIT 300
