-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.warning_answer SET recorded_at = transaction_timestamp()
WHERE quote_id = $1 AND warning = $2 AND recorded_at IS NULL
