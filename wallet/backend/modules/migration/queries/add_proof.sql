-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.proof (digest, environment, run_id)
VALUES (migration.files_digest($1), $2, $1) ON CONFLICT DO NOTHING
