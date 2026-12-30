-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.accept_invitation($1, $2, $3) AS outcome)
SELECT d.outcome FROM done AS d
