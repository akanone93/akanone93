-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.ended_mandate (mandate_id) VALUES ($1) ON CONFLICT (mandate_id) DO NOTHING
