FROM rust:1-bookworm AS build
# Default Cargo features include email (SMTP + SES); it is switched on at run time (see README, Email)
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && touch src/main.rs && echo "fn main() {}" > src/main.rs
#Build all dependencies first
RUN cargo build --release
COPY src ./src
# COPY keeps the host timestamps, which can be older than the stub build above; without touching them cargo
# skips the rebuild and the image ships the empty stub binary
RUN touch src/main.rs
COPY openapi.yaml ./openapi.yaml
COPY templates ./templates
RUN cargo build --release
# Test gate: a failing test fails the image build. --release reuses the dependencies built above.
# The tests read the schema (init.sql, migrations/) from the source tree, so both must be in the image too.
COPY init.sql ./init.sql
COPY migrations ./migrations
RUN cargo test --release

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends libssl3 ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 abacus \
 && mkdir /data && chown abacus /data
COPY --from=build /src/target/release/abacus /usr/local/bin/abacus
USER abacus
ENV ABACUS_DATABASE_URL=/data/abacus.db \
    ABACUS_BIND=0.0.0.0:8080
EXPOSE 8080
ENTRYPOINT ["abacus"]
