-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.information_request (id, case_id, party, movement, asked, answer_by, asked_by)
VALUES ($1, $2, $3, $4, $5, $6, $7)
