-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT t.code, t.shown_on > $2::text::date - 7, t.dismissed FROM insight.tip AS t WHERE t.party_id = $1
ORDER BY t.shown_on DESC, t.code LIMIT 200
