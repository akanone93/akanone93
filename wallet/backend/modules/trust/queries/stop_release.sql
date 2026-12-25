-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.trusted_person SET released_at = NULL
WHERE relation_id = $1 AND scope_held AND released_at > transaction_timestamp()
