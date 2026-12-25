-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT party_id, content, until_at, until_at >= transaction_timestamp(), confirmed_by,
    relation_id, approval_id, declined_by, decline_note
FROM trust.payment_wait WHERE movement_id = $1
LIMIT 1
