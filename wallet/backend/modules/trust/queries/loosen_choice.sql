-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.choice SET pending_first = $2, pending_wait = $3,
    pending_from = transaction_timestamp() + make_interval(secs => $4::bigint), pending_proof = $5
WHERE party_id = $1
RETURNING pending_from
