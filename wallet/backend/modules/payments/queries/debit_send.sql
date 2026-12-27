-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.debit SET sent = true, class = $2, cap = $3,
    mandate_id = CASE WHEN $2 = 'mandate' THEN $4 END
WHERE id = $1 AND state = 'announced' AND NOT sent
