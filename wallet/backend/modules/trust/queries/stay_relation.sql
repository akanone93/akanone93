-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.trusted_person SET state = 'active', ends_at = NULL, next_above = NULL, next_also = NULL
WHERE relation_id = $1 AND state = 'leaving' AND ends_at > transaction_timestamp()
