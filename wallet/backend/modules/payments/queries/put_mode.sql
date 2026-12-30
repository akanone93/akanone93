-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.debit_choice AS c (party_id, mode, approval_id) VALUES ($1, $2, $3)
ON CONFLICT (party_id) DO UPDATE SET mode = excluded.mode,
    approval_id = coalesce(excluded.approval_id, c.approval_id)
