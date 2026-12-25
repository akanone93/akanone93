-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.party_id FROM onboarding.data_review AS r
WHERE r.id = $1 AND r.state IN ('scheduled', 'reminded')
LIMIT 1
