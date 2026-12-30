-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.notice_watch SET told_at = transaction_timestamp()
WHERE party_id = $1 AND told_at IS NULL
