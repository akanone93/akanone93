-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT k.outcome, k.record FROM consent.withdraw($1, $2, $3) AS k)
SELECT d.outcome, d.record FROM done AS d
