-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.case_opening (case_id, staff, reason_code)
VALUES ($1, $2, $3)
