-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
WITH found AS MATERIALIZED (SELECT c.word, c.turn, c.answer FROM identity.claim_request($1, $2, $3, $4, $5) AS c)
SELECT f.word, f.turn, f.answer FROM found AS f
