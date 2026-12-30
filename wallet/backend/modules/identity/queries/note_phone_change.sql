-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
WITH noted AS (SELECT identity.note_phone_change($1, $2, $3, $4, $5) AS word)
SELECT word FROM noted
