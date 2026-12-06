FROM node:22-alpine AS build
WORKDIR /app
# the API reference is generated from the repo's openapi.yaml
COPY openapi.yaml ./openapi.yaml
WORKDIR /app/site
COPY site/package.json site/package-lock.json ./
# shortcut: a stalled registry socket waits 60s then retries, cache mount keeps retries cheap, drop if builds stop stalling
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund --fetch-timeout=60000 --fetch-retries=5
COPY site ./
# The site is static, so the API URL (code samples, playground) and the dashboard URL are baked in at build time.
# They are placeholders here; docker/site-entrypoint.sh swaps in the real ones when the container starts.
ARG NEXT_PUBLIC_API_URL=http://abacus-api.placeholder.invalid
ARG NEXT_PUBLIC_APP_URL=http://abacus-app.placeholder.invalid
ENV NEXT_PUBLIC_API_URL=$NEXT_PUBLIC_API_URL NEXT_PUBLIC_APP_URL=$NEXT_PUBLIC_APP_URL
RUN npm run build

FROM svenstaro/miniserve:alpine
COPY --from=build /app/site/out /site
COPY docker/site-entrypoint.sh /site-entrypoint.sh
EXPOSE 8080
ENTRYPOINT ["/bin/sh", "/site-entrypoint.sh"]
