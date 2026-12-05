# One-shot job: brings the database volume up to date with init.sql + migrations/, then hands it to the api user.
FROM alpine:3.20
RUN apk add --no-cache sqlite
WORKDIR /app
COPY init.sql ./
COPY migrations ./migrations
COPY scripts/migrate.sh ./scripts/migrate.sh
ENTRYPOINT ["/bin/sh", "-c", "/app/scripts/migrate.sh /data/abacus.db && chown -R 10001:10001 /data"]
