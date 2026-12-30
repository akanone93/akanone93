WITH kept AS (
    INSERT INTO operations.system_value AS v (area, name, state, job_id)
    SELECT DISTINCT ON (l.name) $1, l.name, l.state, nullif(l.job, '')
    FROM unnest($2::text[], $3::text[], $4::text[]) AS l (name, state, job)
    ON CONFLICT (area, name) DO UPDATE
    SET state = excluded.state, job_id = excluded.job_id, seen_at = transaction_timestamp()
    RETURNING 1)
SELECT (extract(epoch FROM transaction_timestamp()) * 1000)::bigint
FROM (SELECT count(*) FROM kept) AS done
LIMIT 1
