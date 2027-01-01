-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.holder FROM cards.card AS c WHERE c.id = $1
LIMIT 1
