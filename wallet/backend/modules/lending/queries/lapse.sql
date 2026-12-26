-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.cancellation SET state = 'lapsed'
WHERE state = 'open' AND return_by < $1::text::date
