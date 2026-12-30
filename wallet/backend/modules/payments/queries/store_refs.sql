-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.purchase SET biller_ref = coalesce(biller_ref, $2),
    official_receipt_no = coalesce(official_receipt_no, $3)
WHERE id = $1 AND state = 'succeeded'
