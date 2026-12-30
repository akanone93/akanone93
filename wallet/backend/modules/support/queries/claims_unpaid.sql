-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.movement_id, c.currency, c.granted, c.claimant, c.reference
FROM support.incoming_claim AS c WHERE c.granted > 0 AND c.paid_at IS NULL
ORDER BY c.tried_at NULLS FIRST, c.id LIMIT 100
