-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO transfer.claim_quote (quote_id, receiver_ref, receiver_hash)
SELECT $1, $2, $3
WHERE NOT EXISTS (SELECT 1 FROM transfer.claim_quote q WHERE q.quote_id = $1)
ON CONFLICT (quote_id) DO NOTHING
