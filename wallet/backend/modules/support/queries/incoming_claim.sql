-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.number, c.claimant, c.reference, c.movement_id, c.party_id, c.currency, c.received,
    c.claimed, c.share, c.due_at, c.granted, c.reason_code
FROM support.incoming_claim AS c WHERE c.id = $1
LIMIT 1
