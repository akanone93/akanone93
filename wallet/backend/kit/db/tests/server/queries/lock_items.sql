-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, amount FROM sample.items WHERE id = ANY($1) ORDER BY id FOR UPDATE
