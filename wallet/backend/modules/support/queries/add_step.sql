-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.case_step (subject_id, subject_kind, step, actor, reason)
VALUES ($1, 'complaint', $2, $3, $4)
