import { createOpenAPI } from 'fumadocs-openapi/server';

// .generated/openapi.yaml is written by scripts/prepare-spec.mjs (the repo's openapi.yaml + this deployment's API URL).
export const openapi = createOpenAPI({
  input: ['./.generated/openapi.yaml'],
});
