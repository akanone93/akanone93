SELECT d.person_id FROM operations.decided AS d WHERE d.subject_id = $1 AND d.person_id = $2
LIMIT 1
