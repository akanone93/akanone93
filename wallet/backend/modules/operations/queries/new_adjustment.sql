INSERT INTO operations.adjustment (id, preparer, reason_code, case_id, evidence, currency,
    amount, limit_amount, step_amount, class, accounts, debits, amounts, before, after,
    parties, change_id, preview_hash, expires_at, high, created_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, ($8::bigint[])[1], ($8::bigint[])[2], $9, $10, $11,
    ($12::bigint[])[1 : cardinality($10::text[])],
    ($12::bigint[])[cardinality($10::text[]) + 1 : 2 * cardinality($10::text[])],
    ($12::bigint[])[2 * cardinality($10::text[]) + 1 :],
    $13, $14, $15, transaction_timestamp() + make_interval(secs => $16::bigint), true,
    transaction_timestamp())
