-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The open application of a person that waits for the PIN and the phone.
SELECT a.id FROM onboarding.application AS a
WHERE a.party_id = $1 AND a.kind IN ('new_customer', 'link_customer', 'minor')
    AND a.state NOT IN ('completed', 'refused', 'abandoned', 'expired')
LIMIT 1
