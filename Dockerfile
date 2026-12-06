# syntax=docker/dockerfile:1
# A porta do ecossistema numa imagem só; cada nó é um container dela com a própria configuração (spec 27).

FROM rust:1-slim-bookworm AS construcao
WORKDIR /fonte
COPY Cargo.toml Cargo.lock ./
COPY nucleo nucleo
COPY porta porta
COPY cofre cofre
# O build.rs do núcleo gera os testes de conformidade a partir destes arquivos.
COPY conformidade conformidade
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/fonte/target \
    cargo build --release --locked -p porta --bin porta \
    && cp target/release/porta /usr/local/bin/porta

FROM debian:bookworm-slim
RUN useradd --system --uid 10001 --no-create-home porta \
    && mkdir /dados /arrendamento \
    && chown porta /dados /arrendamento
COPY --from=construcao /usr/local/bin/porta /usr/local/bin/porta
USER porta
# /arrendamento existe para o volume compartilhado entre o decisor de um nó e as réplicas dele (spec 29).
VOLUME /dados
EXPOSE 7000
ENTRYPOINT ["porta"]
CMD ["/config/porta.json"]
