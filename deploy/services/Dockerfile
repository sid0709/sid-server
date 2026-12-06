# One image recipe for the three small services: aliases, crash reports and the IP-protection relay.
#
#   docker build -f deploy/services/Dockerfile --build-arg SERVICE=alias -t sid-alias .     (from the repository root)
#   docker build -f deploy/services/Dockerfile --build-arg SERVICE=crash -t sid-crash .
#   docker build -f deploy/services/Dockerfile --build-arg SERVICE=relay -t sid-relay .
#
# The build needs the Rust toolchain; the image holds the one binary only. SQLite is compiled into it.

FROM rust:1.96-bookworm AS build
ARG SERVICE
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# `--locked`: the build uses exactly the versions in Cargo.lock.
RUN case "$SERVICE" in alias|crash|relay) ;; *) echo "SERVICE must be alias, crash or relay" >&2; exit 1 ;; esac \
    && cargo build --release --locked -p "sid-$SERVICE" \
    && strip "target/release/sid-$SERVICE"

FROM debian:bookworm-slim
ARG SERVICE
RUN useradd --system --uid 10001 --home-dir /data --shell /usr/sbin/nologin sid \
    && mkdir -p /data && chown sid /data
COPY --from=build /src/target/release/sid-${SERVICE} /usr/local/bin/sid-service
USER sid
WORKDIR /data
VOLUME /data
ENV SID_LOG_FORMAT=json
# The health check differs by service and is set in compose.yml (`sid-alias --healthcheck`,
# `sid-crash --healthcheck`, `sid-relay healthcheck`), because the binary is installed as sid-service.
ENTRYPOINT ["sid-service"]
