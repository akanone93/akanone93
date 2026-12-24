-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.request (caller, operation, key, part, content, answer)
VALUES ($1, $2, $3, $4, $5, $6)
