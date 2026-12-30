-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT coalesce(transfer.request_moved($1, $2, $3), '') AS v)
SELECT d.v FROM done AS d
