# P287 — 2.000 conexões por processo

- PASS: cargo fmt --all -- --check e git diff --check.
- PASS: cargo test --locked no Ubuntu 26.04/WSL, 333 testes aprovados
  e 6 ignorados. Abrange validação do teto, 2.000 CONNACK/PINGRESP,
  recusa da conexão excedente, reuso de vaga e recuperação de 2.000
  sessões persistentes sintéticas com recusa de limite inferior.
- PASS: cargo clippy --locked --all-targets -- -D warnings no Ubuntu.
- PASS: ensaio integrado live, com Broker candidato (debug), Client 0.44.0
  e Admin 0.9.0 extraídos de DEBs, em TCP open-lab/loopback. O Admin
  autenticado observou 2.000 conexões e sessões, negou consulta anônima,
  e o Client recebeu a publicação QoS 1 exata com o Broker saturado.
  O Broker encerrou normalmente após reutilização da vaga.
- FAIL: cenário original burst reproduzido duas vezes no binário debug.
  Após DISCONNECT em massa, Broker saiu com código 1. A repetição
  confirmou TimedOut, broker shutdown timed out. O ator serializa e
  grava o documento inteiro por alteração e a parada aguarda o ator
  dentro de 15 s. Falta instrumentação para quantificar o custo por etapa.
- NOT RUN: TLS/mTLS, tráfego sustentado, tempestade de reconexão, ensaio
  Windows a 2.000 e comparação com Mosquitto (binário indisponível no WSL).
  Não foi elevado o teto de bytes do estado nem homologado um nó de produção.
- Próximo gate: perfilar release e comparar rajadas de desconexão e
  reconexão, sem alterar a semântica de durabilidade. Só então testar 5.000.
  Não houve alteração de serviços, commit, tag ou publicação.
- PASS: ensaio integrado drained. Da rajada de DISCONNECT a zero conexões
  e sessões limpas decorreram 29,232 s no build debug. Após essa espera,
  a parada terminou normalmente. Isso não corrige o cenário burst.

## Repetição com build otimizado
- PASS: cargo build --locked --release --bin mqtt-broker.
- PASS: burst, 2.000 conexões, admissão em 11,953 s e parada em 8,991 s,
  abaixo do orçamento de 15 s. Não houve alteração no timeout ou no Broker
  instalado. No mesmo perfil open-lab, o problema reproduzido em debug
  não ocorreu no build otimizado.
- PASS: drained, admissão em 9,494 s, escoamento em 11,879 s e parada
  em 0,032 s. O runner externo terminou com erro de CR em linha vazia
  após as duas invocações Python já terem retornado exit 0 e JSON PASS.
- Binário Linux otimizado SHA-256:
  bda2976047fc6c099de95157859a59663efa9419ac45c4e2fec1f20c47c7400e.
- Resta medir reconexão sob carga e perfilar o custo de commits antes
  do próximo teto. Os resultados não autorizam extrapolar para 5.000.
