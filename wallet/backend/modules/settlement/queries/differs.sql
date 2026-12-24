-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.differs FROM settlement.batch b WHERE b.id = $1
LIMIT 1
