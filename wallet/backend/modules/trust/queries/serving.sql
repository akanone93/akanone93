-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM trust.trusted_person
WHERE trusted_party_id = $1 AND state IN ('active', 'leaving')
LIMIT 1
