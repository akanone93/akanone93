-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.choice SET first_payment = $2, wait_seconds = $3, pending_first = NULL,
    pending_wait = NULL, pending_from = NULL, pending_proof = NULL
WHERE party_id = $1
