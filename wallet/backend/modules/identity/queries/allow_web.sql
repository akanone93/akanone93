-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.web_sign_in SET evidence = $2 WHERE session_id = $1 AND evidence IS NULL
