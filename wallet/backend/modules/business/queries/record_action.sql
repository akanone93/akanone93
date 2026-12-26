-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.record_action($1, $2, $3, $4)::text AS answer)
SELECT coalesce(d.answer, '') AS answer FROM done AS d
