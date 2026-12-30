-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT l.id FROM lending.loan AS l WHERE l.borrower = $1 AND l.id > $2 ORDER BY l.id LIMIT $3
