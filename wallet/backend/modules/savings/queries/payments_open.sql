-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(i)::text FROM savings.insurer_payment AS i
WHERE i.state = 'pay'
ORDER BY i.payment_ref
LIMIT 500
