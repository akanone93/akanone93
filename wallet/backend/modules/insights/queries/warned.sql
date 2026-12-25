-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM insight.warning AS w
WHERE w.party_id = $1 AND w.account_id = $2 AND w.sent_on > $3::text::date - 7 LIMIT 1
