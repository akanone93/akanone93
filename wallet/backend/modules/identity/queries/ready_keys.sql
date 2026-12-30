-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- How many keys can sign now ($1 is the overlap in seconds): two are enough, one for the work and
-- one in reserve.
SELECT count(*) FROM (SELECT FROM identity.token_key
    WHERE ended_at IS NULL AND listed_at <= statement_timestamp() - $1::integer * interval '1 second'
    LIMIT 2) AS ripe
