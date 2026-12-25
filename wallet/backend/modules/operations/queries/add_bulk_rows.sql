INSERT INTO operations.bulk_row (bulk_id, line, subject_id, party_id)
SELECT $1, l.line, l.subject, l.party FROM unnest($2::text[], $3::text[]) WITH ORDINALITY AS l (subject, party, line)
