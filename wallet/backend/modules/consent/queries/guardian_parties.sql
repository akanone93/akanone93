-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT r.party_id FROM consent.record AS r
WHERE r.state = 'given' AND r.given_by <> r.party_id AND ($1::text IS NULL OR r.party_id > $1)
ORDER BY r.party_id LIMIT $2
