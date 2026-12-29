-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT support.request_callback($1, $2, $3, $4, $5) AS done)
SELECT d.done::text FROM done AS d
