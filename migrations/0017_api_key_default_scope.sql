-- 0017: default_namespace and default_environment are mandatory on new API keys; backfill the old ones.
--   default_namespace    'default' when the key's scope covers it, else the first in-scope namespace by name.
--   default_environment  the lowest in-scope environment in the pipeline (smallest position, then name).
-- A key whose scope matches no existing namespace/environment keeps NULL.
UPDATE api_keys SET default_namespace = (
    SELECT n.name FROM namespaces n
    WHERE EXISTS (SELECT 1 FROM json_each(api_keys.namespaces) j WHERE j.value IN ('*', n.name))
    ORDER BY n.name = 'default' DESC, n.name
    LIMIT 1
) WHERE default_namespace IS NULL OR default_namespace = '';

UPDATE api_keys SET default_environment = (
    SELECT e.name FROM environments e
    WHERE EXISTS (SELECT 1 FROM json_each(api_keys.environments) j WHERE j.value IN ('*', e.name))
    ORDER BY e.position, e.name
    LIMIT 1
) WHERE default_environment IS NULL OR default_environment = '';
