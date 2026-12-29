-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.warning_answer SET left_at = transaction_timestamp()
WHERE quote_id = $1 AND warning = $2 AND answer IS NULL AND left_at IS NULL
