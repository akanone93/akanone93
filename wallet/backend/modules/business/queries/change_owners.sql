-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.change_owners($1, $2, $3::text::jsonb) AS answer)
SELECT d.answer FROM done AS d
