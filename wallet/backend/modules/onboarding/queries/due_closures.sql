-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id FROM onboarding.closure AS c
WHERE NOT c.finished AND (c.state <> 'waiting' OR c.effective_at <= transaction_timestamp()
    OR (c.initiator = 'customer' AND NOT c.restricted))
-- What was never tried comes first.
ORDER BY c.tried_at NULLS FIRST, c.id LIMIT $1
