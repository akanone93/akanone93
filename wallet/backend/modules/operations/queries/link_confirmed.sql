SELECT coalesce(bool_or(l.declared_by = l.person_id), false)
    AND coalesce(bool_or(l.declared_by <> l.person_id), false)
FROM operations.staff_link AS l
WHERE l.person_id = $1 AND l.party_id = $2 AND l.kind = $3
LIMIT 1
