-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT insight.hide_tip($1, $2) AS hidden)
SELECT d.hidden FROM done AS d
