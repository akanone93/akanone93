-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.reference, f.action FROM market.closure_obligations($1) AS f)
SELECT d.reference, d.action FROM done AS d LIMIT 400
