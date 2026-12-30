-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The row stays locked until the transaction ends, so two uses of one key follow each other.
INSERT INTO report.request_key AS k (caller, operation, key, content)
VALUES ($1, $2, $3, $4)
ON CONFLICT (caller, operation, key) DO UPDATE SET content = k.content
RETURNING xmax = 0, k.content = $4, k.answer
