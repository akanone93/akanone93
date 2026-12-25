-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.gl_line (business_date, account, currency, debit, credit)
SELECT $1::text::date, l.account, l.currency, l.debit, l.credit
FROM jsonb_to_recordset($2::text::jsonb)
    AS l (account text, currency text, debit bigint, credit bigint)
