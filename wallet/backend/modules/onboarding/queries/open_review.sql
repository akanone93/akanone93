-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id, r.state, r.level_before, r.lowered_to, r.lowered FROM onboarding.data_review AS r
WHERE r.party_id = $1 AND r.state <> 'done'
LIMIT 1
