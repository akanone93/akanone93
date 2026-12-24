-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.case_file (id, kind, subject, party, due_at)
VALUES ($1, $2, $3, $4, transaction_timestamp() + $5::bigint * interval '1 second')
ON CONFLICT (subject, kind) WHERE state <> 'decided' DO NOTHING
