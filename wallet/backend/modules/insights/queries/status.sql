-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.state, s.consent_no, s.consent_record_id, s.cursor, to_char(s.synced_to AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
FROM insight.status AS s WHERE s.party_id = $1 LIMIT 1
