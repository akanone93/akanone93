-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT onboarding.use_code($1, $2, $3, $4) AS word)
SELECT d.word FROM done AS d
