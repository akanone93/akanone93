-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT l.id FROM lending.loan AS l WHERE l.state IN ('accepted', 'disbursing')
ORDER BY l.id LIMIT $1
