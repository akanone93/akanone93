-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.screening (id, subject, cause, movement, state, list_versions, hits)
VALUES ($1, $2, $3, $4, $5, $6, $7)
