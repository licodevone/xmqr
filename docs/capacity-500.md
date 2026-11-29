# Capacidade de um nó com o ecossistema XMQR

O P274 elevou o teto a 1.000 conexões e sessões. O candidato P287 eleva
ambas as quotas configuráveis a 2.000 sem mudar o padrão de 64. O ensaio P272 separa as conexões do broker, a carga
de mensagens e o acesso operacional aos outros componentes.

| Componente | Como usa a capacidade |
| --- | --- |
| Broker | Uma quota de conexões compartilhada pelos listeners e outra para sessões, inclusive as persistentes desconectadas. |
| Client | Uma conexão por execução de publicação ou assinatura. Várias mensagens podem usar a mesma conexão. |
| Bridge | Cada rota usa uma conexão em cada ponta. A ponta no nó consome uma vaga. |
| Admin | A visão geral consulta o monitor por HTTP, fora da quota MQTT. O console abre conexões MQTT via Client. O painel limita 16 requisições em processamento, 32 conexões HTTP e 64 sessões de login quando a autenticação por usuário está habilitada. |
| Manager Windows e Ubuntu | Inventaria e consulta serviços locais via SCM ou systemd. O inventário de até 64 componentes é independente do número de dispositivos MQTT. |

Para manter o console utilizável, deixe vagas para sua assinatura e para
a publicação enquanto ambos estiverem ativos. Exemplo com 1.000 vagas
e console usando duas conexões simultâneas, sem bridge: 998 ficam para
dispositivos. Uma bridge, observador MQTT ou serviço Client ativo também
entra na conta. Verifique a quota de sessões se houver dispositivos offline.

## Aceite em Ubuntu

Compile os binários Linux das fontes sob teste e escolha um diretório
nativo gravável para o estado temporário. O ensaio exige Python 3.11+,
permissão de loopback e descritores disponíveis para os sockets e arquivos.
Confira o limite do processo que executa o broker e do gerador com
`ulimit -n`. No laboratório de 1.000 conexões, use uma folga sobre os
1.000 sockets, por exemplo 2.048 descritores. Para 2.000 conexões,
use pelo menos 4.096 descritores no broker e no gerador. Use os binários por caminho explícito.

```sh
python3 -B scripts/verify_suite_500.py \
  --broker /caminho/mqtt-broker --client /caminho/mqtt-client \
  --admin /caminho/xmqr-admin --state-root /caminho/laboratorio \
  --connections 1000
```

O ensaio usa 999 conexões wire e uma conexão do Client nesse perfil,
confirma o contador autenticado do Admin e envia uma publicação QoS 1
com o nó saturado. Com `--connections 2000`, são 1.999 conexões wire e
uma do Client. Também verifica a recusa da conexão excedente e a
reutilização da vaga. O modo `live` (padrão) encerra o Broker com as
conexões vivas. Use `drained` para medir o tempo até zerar as conexões e
sessões limpas antes de encerrar, ou `burst` para enviar todos os
DISCONNECT e imediatamente sinalizar a parada. São cenários diferentes.
`--connections 500` mantém o cenário original e
é o padrão do script. A saída JSON identifica os binários por versão e SHA-256.

Para os Managers, execute as [fixtures Ubuntu](../tools/linux-manager/README.md)
e [os testes Windows](../tools/windows-manager/README.md). O teste com
SCM/systemd real deve rodar em instalação descartável, consultando o estado
do serviço durante o ensaio e sem reiniciar o broker.

## Medição de publicações

1.000 dispositivos com uma publicação a cada 10 s oferecem em média
100 publicações/s. Uma rajada pode entregar as 1.000 juntas. Para estimar
o máximo sustentado, eleve a taxa gradualmente com conexões fixas e
registre publicações aceitas, entregas, p95/p99, perdas, RAM, CPU e filas.
Faça a medição com QoS, TLS/mTLS, fan-out e armazenamento equivalentes ao
uso real. O ensaio de ocupação do P272 complementa o
[plano de medição P270](../prompts/broker/270-performance-baseline-044.md).

## Caminho para 30.000–50.000 por nó

Compare XMQR e Mosquitto no mesmo Linux, com a mesma máquina, geradores,
versão MQTT, TLS/mTLS, perfil de sessões, fan-out e carga. Resultados com
persistência periódica e com commit durável antes do ACK devem ser
identificados separadamente. Não inferir equivalência de durabilidade.

1. Fechar o degrau de 2.000 separando parada com clientes vivos (`live`),
   desconexão seguida de espera até zero (`drained`) e desconexão em massa
   seguida de parada imediata (`burst`). Medir também reconexão e retomada.
2. Antes de elevar para 5.000, medir onde o tempo cresce. O caminho atual
   clona, valida e serializa o documento inteiro a cada commit. Testar
   WAL incremental e agrupamento de commits caso esse caminho domine,
   preservando ordenação, replay, ACL e durabilidade antes dos ACKs.
3. Testar 5.000, 10.000, 20.000, 30.000 e 50.000 em Linux dedicado.
   Em cada degrau registrar CPU, RSS, descritores, filas, seletividade do
   fan-out, I/O, publicação/entrega por segundo, p95/p99, perdas,
   tempestade de reconexões, tempo de parada e restauração. Comparar
   clientes ociosos, tráfego constante e rajadas, com e sem sessões offline.
4. Usar geradores em máquinas ou IPs separados para distinguir o limite
   de portas efêmeras do limite do Broker. Reservar descritores no Broker
   e nos geradores e conferir rede, balanceador e disco. Definir o SLA
   antes de divulgar um número de capacidade sustentada.
5. Avaliar múltiplos nós em trilha separada. Afinidade pode manter o
   cliente no nó que possui sua sessão, mas não garante recuperação se
   o nó cair. Failover exige uma estratégia de estado, ownership e
   entrega demonstrada em teste. Bridge não equivale a cluster.
