-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT subject, movement, state FROM risk.screening WHERE id = ANY($1) ORDER BY id LIMIT 1 FOR UPDATE
