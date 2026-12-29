-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.warning_answer SET answer = $3, answered_at = transaction_timestamp(),
    language = $4, text_version = $5, channel = $6, pass_hash = $7
WHERE quote_id = $1 AND warning = $2 AND answer IS NULL
