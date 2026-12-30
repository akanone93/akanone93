-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO consent.terms (purpose, text_id, text_version, mode, effective_from, accept_by)
VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING
