-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO config.trial (kind, content_hash, run, result) VALUES ($1, decode($2, 'hex'), $3, $4)
ON CONFLICT DO NOTHING
