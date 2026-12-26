-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.hardship SET state = 'lapsed'
WHERE state IN ('requested', 'proposed') AND answer_by < $1::text::date
