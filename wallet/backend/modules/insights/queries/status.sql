-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.state, s.consent_no, s.consent_record_id, s.cursor, s.synced_to::text
FROM insight.status AS s WHERE s.party_id = $1 LIMIT 1
