-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.notice_read (party_id, notice_id)
SELECT $1, n.id FROM trust.fraud_notice AS n WHERE n.id = $2 AND n.state = 'active'
ON CONFLICT DO NOTHING
