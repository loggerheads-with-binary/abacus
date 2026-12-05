FROM node:22-alpine AS build
WORKDIR /ui
COPY ui/package.json ui/package-lock.json ./
RUN npm ci
COPY ui ./
RUN npm run build

FROM svenstaro/miniserve:alpine
COPY --from=build /ui/dist /srv
COPY docker/ui-entrypoint.sh /ui-entrypoint.sh
EXPOSE 8080
ENTRYPOINT ["/bin/sh", "/ui-entrypoint.sh"]
