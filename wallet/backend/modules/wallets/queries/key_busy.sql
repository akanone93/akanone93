-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM wallet.posting_step AS s
WHERE s.subject = $1 AND s.state <> 'refused'
LIMIT 1
