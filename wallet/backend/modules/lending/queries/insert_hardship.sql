-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.hardship (loan_id, reason_code, note_ref, answer_by)
VALUES ($1, $2, nullif($3, ''), $4::text::date) RETURNING id::text
