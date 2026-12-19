# syntax=docker/dockerfile:1
# A porta do Hifa numa imagem só; cada nó é um container dela com a própria configuração (spec 27).

FROM rust:1-slim-bookworm AS construcao
WORKDIR /fonte
COPY Cargo.toml Cargo.lock ./
COPY nucleo nucleo
COPY porta porta
COPY cofre cofre
# O workspace declara a memória como membro: sem ela, o cargo não carrega o workspace, mesmo construindo só a porta.
COPY memoria memoria
# O build.rs do núcleo gera os testes de conformidade a partir destes arquivos.
COPY conformidade conformidade
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/fonte/target \
    cargo build --release --locked -p porta --bin porta \
    && cp target/release/porta /usr/local/bin/porta

# A testadora da spec 31: a medição, rodada numa máquina da mesma rede dos nós.
# docker build --target testador .
FROM construcao AS construcao_do_testador
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/fonte/target \
    cargo build --release --locked -p porta --example medicao_nos \
    && cp target/release/examples/medicao_nos /usr/local/bin/medicao_nos

FROM debian:bookworm-slim AS testador
RUN useradd --system --uid 10001 --no-create-home testador
COPY --from=construcao_do_testador /usr/local/bin/medicao_nos /usr/local/bin/medicao_nos
COPY implantacao/config /testes/config
WORKDIR /testes
USER testador

# A porta: o último alvo, e o padrão de `docker build`.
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
