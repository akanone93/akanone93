-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM risk.clearance AS c
    WHERE c.subject = $1 AND c.list = $2 AND c.entry = $3 AND c.entry_fingerprint = $4
        AND c.person_fingerprint = $5 AND c.valid_until > transaction_timestamp())
LIMIT 1
