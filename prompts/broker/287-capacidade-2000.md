# P287 v1.0 — 2.000 conexões e sessões por processo

Entrada: branch codex/p286-validacao-045, HEAD 73d9a8f; versão 0.45.0 publicada.
Objetivo: permitir opt-in para 2.000 conexões e sessões, sem alterar padrão 64.
Escopo: configuration.rs, mqtt/limits.rs, testes de configuração e TCP,
harness de capacidade e guias de configuração. Não alterar formato do estado,
teto de bytes, TLS, QoS, versão, serviços instalados ou publicação.

Migração: configurações existentes permanecem válidas. Para voltar à 0.45.0,
reduzir ambas as quotas a até 1.000 e verificar que o estado cabe nelas ou
restaurar backup compatível. Sessões persistentes offline contam na quota.
Sem garantia de capacidade sustentada ou de volume de estado por sessão.

Aceite: TOML/env e validador interno aceitam 2.000 e rejeitam 2.001; gate TCP
isolado em Ubuntu comprova 2.000 CONNACKs simultâneos, PINGRESP, recusa N+1 e
reuso de vaga; fmt, testes e Clippy; registrar o que não for executável.

## Revisão v1.1 — desligamento sob pressão
O teste TCP e a recuperação de 2.000 sessões passaram. O ensaio integrado
falhou na parada imediata após enviar DISCONNECT em massa. Separar dois
cenários explícitos, medir o escoamento das desconexões de clientes e
testar SIGTERM com conexões vivas. Manter o cenário original reproduzível.
Não aumentar timeout do Broker, relaxar durabilidade ou promover o teto
acima de 2.000 antes do relatório de reconexão e persistência.
