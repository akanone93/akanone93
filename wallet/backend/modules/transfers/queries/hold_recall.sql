-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT transfer.hold_recall($1::text::uuid, $2, $3, $4::text::timestamptz) AS v)
SELECT d.v FROM done AS d
