-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.reschedule (loan_id, cause, rows) VALUES ($1, $2, $3::text::jsonb)
