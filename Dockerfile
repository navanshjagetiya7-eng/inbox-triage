FROM rust:1.85-slim AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /app/target/release/inbox-triage /app/inbox-triage
COPY public ./public
COPY sample-data ./sample-data
ENV HOST=0.0.0.0 \
    PORT=4000 \
    PUBLIC_DIR=/app/public
EXPOSE 4000
CMD ["/app/inbox-triage"]
