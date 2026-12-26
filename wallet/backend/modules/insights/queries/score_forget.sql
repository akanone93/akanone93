-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE insight.score_view SET score = NULL, scale = NULL, as_of = NULL, factor_codes = NULL
WHERE party_id = $1 AND state = 'shown' AND score IS NOT NULL
