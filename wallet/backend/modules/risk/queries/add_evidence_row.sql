-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.evidence (case_id, kind, reference, added_by) VALUES ($1, $2, $3, $4) ON CONFLICT (case_id, kind, reference) DO NOTHING
