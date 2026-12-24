-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.session_proof (proof_hash, session_id, kind, passed, at)
VALUES ($1, $2, $3, true, transaction_timestamp())
ON CONFLICT DO NOTHING
RETURNING kind
