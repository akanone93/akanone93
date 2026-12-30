-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.id FROM payment.biller b
WHERE b.external_code = $1 AND b.kind = $2 AND b.state <> 'stopped'
ORDER BY b.source, b.id LIMIT 1
