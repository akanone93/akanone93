-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.recovery_confirmation
    (recovery_id, kind, confirmer, second, outlet, document_kind, evidence, expires_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, transaction_timestamp() + make_interval(secs => $8::integer))
RETURNING expires_at
