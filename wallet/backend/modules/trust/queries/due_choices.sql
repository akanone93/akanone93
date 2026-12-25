-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.choice SET first_payment = pending_first, wait_seconds = pending_wait,
    pending_first = NULL, pending_wait = NULL, pending_from = NULL, pending_proof = NULL
WHERE party_id IN (SELECT party_id FROM trust.choice
    WHERE pending_from <= transaction_timestamp() ORDER BY pending_from LIMIT $1 FOR UPDATE SKIP LOCKED)
RETURNING party_id, transaction_timestamp()
