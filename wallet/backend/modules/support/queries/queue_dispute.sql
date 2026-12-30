-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.dispute_outbox (dispute_id, kind, code, priority)
VALUES ($1, $2, $3, $4)
