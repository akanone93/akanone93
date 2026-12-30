-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.token (purchase_id) VALUES ($1) ON CONFLICT (purchase_id) DO NOTHING
