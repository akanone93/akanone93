-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.party_id, encode(a.identity_hash, 'hex') FROM onboarding.application AS a
WHERE a.id = ANY($1) AND a.state = 'completed' AND a.identity_hash IS NOT NULL
    AND a.kind IN ('new_customer', 'link_customer')
LIMIT 100
