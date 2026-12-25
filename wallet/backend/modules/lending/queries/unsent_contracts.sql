-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT l.id, l.borrower, o.contract_ref FROM lending.loan AS l
    JOIN lending.offer AS o ON o.application_id = l.application_id AND o.version = l.offer_version
WHERE NOT l.contract_sent ORDER BY l.id LIMIT $1
