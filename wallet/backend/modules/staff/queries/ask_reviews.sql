-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.unit, f.asked FROM staff.ask_reviews() AS f)
SELECT d.unit, d.asked FROM done AS d
