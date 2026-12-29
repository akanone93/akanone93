-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Only the keys that the published list has held.
UPDATE identity.token_key SET listed_at = statement_timestamp()
WHERE listed_at IS NULL AND ended_at IS NULL AND name = ANY(string_to_array($1, ','))
