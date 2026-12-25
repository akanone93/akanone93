-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE settlement.batch b SET state = 'closed', kind = f.kind, seq_to = f.seq_to,
    cut_at = date_trunc('milliseconds', transaction_timestamp()),
    closed_at = date_trunc('milliseconds', transaction_timestamp()),
    business_date = f.business_date, gross = f.gross, fees = f.fees, taxes = f.taxes,
    refunds = f.refunds, chargebacks = f.chargebacks, corrections = f.corrections,
    carried_in = f.carried_in, reserve_released = f.reserve_released,
    debt_recovered = f.debt_recovered, reserve_kept = f.reserve_kept, charge = f.charge,
    payout = f.payout, carried_out = f.carried_out, float_kept = f.float_kept, line_count = f.line_count,
    lines_hash = decode(f.lines_hash, 'hex'),
    warnings = coalesce(array(SELECT jsonb_array_elements_text(f.warnings)), '{}'),
    money_step = f.money_step, differs = f.differs,
    movements = coalesce(array(SELECT jsonb_array_elements_text(f.movements)), '{}'),
    prepared_by = f.prepared_by, pay_to = f.pay_to, destination_id = f.destination_id,
    delay_bound = to_timestamp(f.delay_bound::double precision / 1000)
FROM jsonb_to_record($2::text::jsonb) AS f (kind text, seq_to bigint, business_date date,
    gross bigint, fees bigint, taxes bigint, refunds bigint, chargebacks bigint,
    corrections bigint, carried_in bigint, reserve_released bigint, debt_recovered bigint,
    reserve_kept bigint, charge bigint, payout bigint, carried_out bigint, float_kept bigint, line_count integer,
    lines_hash text, warnings jsonb, money_step bigint, differs boolean, movements jsonb,
    prepared_by text, pay_to text, destination_id text, delay_bound bigint)
WHERE b.id = $1 AND b.state = 'open'
