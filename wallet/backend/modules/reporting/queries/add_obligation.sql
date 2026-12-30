-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.submission (id, obligation_code, due_at, state, definition_code, remind_at)
VALUES ($1, $2, timestamptz 'epoch' + $3::bigint * interval '1 millisecond', 'open', $4,
    timestamptz 'epoch' + $5::bigint * interval '1 millisecond')
ON CONFLICT (obligation_code, due_at) DO NOTHING
