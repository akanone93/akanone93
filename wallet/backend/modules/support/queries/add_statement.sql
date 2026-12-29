-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.case_statement
    (id, subject_id, subject_kind, side, kind, body, authority, at)
VALUES ($1, $2, 'complaint', $3, $4, $5, $6, $7)
