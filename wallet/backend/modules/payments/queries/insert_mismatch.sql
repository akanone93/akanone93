-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.mismatch (lookup_id, wrong) VALUES ($1, $2) ON CONFLICT (lookup_id) DO NOTHING
