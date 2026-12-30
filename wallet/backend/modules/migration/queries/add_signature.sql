-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.signature (run_id, signer, totals) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING
