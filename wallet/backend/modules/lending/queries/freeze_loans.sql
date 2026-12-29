-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.loan AS l SET frozen = true, review_reason = 'deceased',
    auto_state = CASE WHEN l.auto_state = 'on' THEN 'ending' ELSE l.auto_state END
WHERE l.borrower = $1 AND l.state NOT IN ('repaid', 'cancelled') AND NOT l.frozen
