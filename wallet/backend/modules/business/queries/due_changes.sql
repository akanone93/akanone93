-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id::text FROM business.change c
WHERE c.state = 'waiting' AND c.effective_at <= transaction_timestamp()
ORDER BY c.effective_at LIMIT 100
