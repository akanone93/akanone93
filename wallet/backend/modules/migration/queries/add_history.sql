-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.history (environment, key_hash, wallet_id, sealed, run_id)
SELECT $1, decode(x.key_hash, 'hex'), x.wallet, decode(x.sealed, 'hex'), $2
FROM jsonb_to_recordset($3::text::jsonb) AS x (key_hash text, wallet text, sealed text)
ON CONFLICT DO NOTHING
