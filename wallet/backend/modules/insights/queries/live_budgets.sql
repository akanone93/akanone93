-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM insight.budget AS x
WHERE x.party_id = $1 AND x.state <> 'ended' LIMIT 1
