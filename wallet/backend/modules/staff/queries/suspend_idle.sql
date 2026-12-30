-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT x.id FROM staff.suspend_idle() AS x (id))
SELECT d.id FROM done AS d
