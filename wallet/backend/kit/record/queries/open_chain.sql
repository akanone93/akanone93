-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO {module}.kit_chains (chain, part, seq, hash, sent)
VALUES ($1, $2, 0, decode(repeat('00', 32), 'hex'), 0) ON CONFLICT DO NOTHING
