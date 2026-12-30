-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.sent (run_id, receiver) SELECT $1, unnest($2::text[])
ON CONFLICT (run_id, receiver) DO NOTHING
