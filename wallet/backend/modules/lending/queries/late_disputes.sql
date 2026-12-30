-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT b.loan_id FROM lending.bureau_record AS b
WHERE b.state = 'disputed' AND b.due_at < transaction_timestamp() ORDER BY b.due_at LIMIT $1
