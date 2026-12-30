-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.id, b.agreement_version, b.seq_from, b.number FROM settlement.batch b
WHERE b.counterparty = $1 AND b.currency = $2 AND b.state = 'open'
LIMIT 1
