-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE transfer.payee SET state = CASE WHEN state = 'blocked' THEN state ELSE 'new' END,
    target_party_id = $2, target_wallet_id = $3, external_ref = $4, masked = $5,
    last_check_id = NULL, etag = etag + 1
WHERE id = $1 AND state IN ('new', 'confirmed')
