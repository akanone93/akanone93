-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO identity.code_view (recovery_id, party_id, staff_id, reason_code)
VALUES ($1, $2, $3, $4)
