-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM market.version AS v WHERE v.artifact = $1 AND v.state <> 'draft'
    AND (v.mini_app_id, v.number) <> ($2, $3))
LIMIT 1
