-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.report_fact (report_id, request, sealed) VALUES ($1, $2, $3)
ON CONFLICT (request) DO NOTHING
RETURNING id
