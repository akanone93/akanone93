-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO config.release (id, title, reason, created_by)
VALUES ($1, $2, $3, $4)
