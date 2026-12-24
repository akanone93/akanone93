-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.approval (id, reference, kind, subject, party_id, level, content,
    content_hash, session_id, expires_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9,
    least($10::timestamptz, transaction_timestamp() + make_interval(secs => $11::integer)))
ON CONFLICT (reference) DO NOTHING
RETURNING id
