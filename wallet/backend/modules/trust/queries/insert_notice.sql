-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.fraud_notice (warnings, starts_at, until_at, published_by, second_by, most)
VALUES ($1, $2, $3, $4, $5, $6)
RETURNING id
