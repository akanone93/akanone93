-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.case_link (case_id, other_id, relation) VALUES ($1, $2, 'follows')
ON CONFLICT DO NOTHING
