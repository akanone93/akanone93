-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT accounts.see_entries($1, $2, $3::text::jsonb) AS told) SELECT d.told::text FROM done AS d
