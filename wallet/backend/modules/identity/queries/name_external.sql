-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.external_sign_in SET party_id = $2, subject_hash = $3, evidence = $4
WHERE session_id = $1 AND party_id IS NULL
RETURNING session_id
