-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT onboarding.claim_identity($1, $2) AS word)
SELECT d.word FROM done AS d
