-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.creation (loan_id, approval_id) VALUES ($1, nullif($2, ''))
