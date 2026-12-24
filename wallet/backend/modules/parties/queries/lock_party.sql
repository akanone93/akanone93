-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f.state, f.level, f.contact_key, f.protected_key FROM party.lock_party($1) AS f
)
SELECT d.state, d.level, d.contact_key, d.protected_key FROM done AS d
