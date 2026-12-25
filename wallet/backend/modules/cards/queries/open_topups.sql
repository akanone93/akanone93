-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT t.id::text FROM cards.topup AS t WHERE t.state = 'taking' ORDER BY t.id LIMIT 200
