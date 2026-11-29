# Checkpoint XMQR — 2026-11-29

Resumo de continuidade, não transcrição integral. Retomar por este arquivo e conferir Git, releases e serviços antes de agir.

## Manager Windows

A instalação em Program Files rodava um executável idêntico por SHA-256 ao ZIP da pré-release Manager 0.1.1. O menu compacto P280/P285 já estava no branch codex/p286-validacao-045, mas a cópia em LocalAppData era temporária. O executável compacto foi instalado no mesmo caminho previsto na inicialização do Windows, com backup do original. O hash do novo executável foi confirmado e só o processo do Manager foi reiniciado. Broker e Client mantiveram os mesmos PIDs e o Admin permaneceu parado. Novo login e inspeção visual da largura não foram feitos. A release do Manager não foi alterada.

## Broker e Client publicados

- [Broker 0.45.0](https://github.com/licodevone/xmqr/releases/tag/v0.45.0), commit bfac6a3b9594d4ac942936d0f5f94379eeaad36f.
- [Client 0.44.0](https://github.com/licodevone/xmqr-client/releases/tag/v0.44.0), commit 987844a40f8ae6b7167b3394ddea79301ec08a7e.

Pré-releases experimentais com MSI Windows x64, DEB Ubuntu 26.04 amd64 e SHA256SUMS.txt. As tags e os seis downloads foram conferidos depois da publicação. [CI Windows integrada](https://github.com/licodevone/xmqr/actions/runs/45717093660) validou upgrade, rollback, preservação do estado e Client no SCM. O PC ficou com Broker e Client 0.43.0. Para atualizar futuramente, usar janela de manutenção, backup privado e verificação MQTT. Instalação local é separada de publicação.

## Candidato P287 — capacidade

Alterações locais em codex/p286-validacao-045 elevam o teto opt-in a 2.000 conexões e sessões por processo, mantendo padrão 64 e documento limitado a 1.000.000 bytes. Não foram incluídas na release 0.45.0. No Ubuntu 26.04/WSL, 333 testes Rust passaram e 6 foram ignorados. Fmt e Clippy passaram. O ensaio TCP e o integrado confirmaram 2.000 conexões, recusa da excedente, reuso de vaga, visibilidade pelo Admin e QoS 1 em saturação.

Parar com clientes vivos passou. O build de desenvolvimento excedeu o prazo de 15 s após DISCONNECT em massa e parada imediata. No build otimizado, o mesmo cenário passou em 8,991 s. Esperando o escoamento antes de parar, o build otimizado levou 11,879 s para zerar as sessões e 0,032 s para parar. Timeout e garantias de persistência permaneceram inalterados.

- [Prompt P287](../../prompts/broker/287-capacidade-2000.md)
- [Registro dos testes](../../prompts/registros/P287-capacidade-2000.md)
- [Roteiro de escala](../capacity-500.md)
- [Diário da retomada](../chat/2026-11-29.md)

## Retomada

1. Conferir o diff local P287 antes de mexer nele. Não houve commit, push ou publicação desse candidato.
2. Medir reconexão em massa, TLS/mTLS, tráfego sustentado e recuperação em Linux com build otimizado. Separar capacidade de sockets de carga de mensagens e persistência. Comparar com Mosquitto no mesmo hardware e com condições equivalentes.
3. Se as medições apontarem para o commit do documento inteiro, avaliar WAL incremental ou agrupamento sem antecipar ACKs. Só avançar para 5.000 depois de esclarecer esse custo e fechar os critérios do degrau de 2.000.
4. Tratar 30–50 mil como meta. Medir por nó antes de decidir se a distribuição é necessária. Bridge ou balanceador não comprovam recuperação de sessão entre nós.

Trabalho de capacidade pausado a pedido do usuário. Nenhum ensaio ou agente precisa continuar em segundo plano.
