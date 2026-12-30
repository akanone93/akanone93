-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT k.outcome, k.request_id FROM consent.start_request($1, $2, $3, $4, $5, $6, $7, $8) AS k)
SELECT d.outcome, d.request_id FROM done AS d
