-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.notice_watch AS w SET told_at = transaction_timestamp()
WHERE w.notice_id = $1 AND w.party_id = $2
