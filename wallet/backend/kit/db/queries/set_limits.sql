-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Time-outs hold for this transaction only. Names are always written with their schema.
SELECT set_config('statement_timeout', $1, true), set_config('lock_timeout', $2, true),
    set_config('transaction_timeout', $3, true),
    set_config('idle_in_transaction_session_timeout', $3, true),
    set_config('search_path', 'pg_catalog, pg_temp', true)
