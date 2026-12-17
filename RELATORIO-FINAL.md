# HAM-VODKA-Lite 2.2 | GTX 1650 de 4 GB

## Ensaio de imagem e desempenho de 16/12/2026

**Começar pela opção 40 — Equilíbrio 2.2.** A opção 1 continua usando
ham21 e permanece selecionada em uma abertura nova. Atualizar preserva
a seleção atual. O motor experimental fica em target/ham22. Para desfazer
o teste, fechar o jogo e voltar à opção 1. Não alterar o settings.ini.

| Opção | Ajustes em relação à 1 | Resolução interna prevista | Nitidez FSR |
|---|---|---:|---:|
| 1 | Referência de estabilidade, ham21 | 640×368 | 0,1 |
| 40 | Redução de efeitos secundários, ham22 | 640×368 | 0,2 |
| 41 | Mesmos efeitos da 40, escala 0,54 | 688×384 | 0,2 |
| 42 | Efeitos da 1, ham22 | 640×368 | 0,2 |

O motor 2.2 usa as opções gráficas já mapeadas na base local. A 40 e a
41 solicitam qualidade baixa para sombras na grama, volumetria e sua
iluminação. Desligam sombras de partículas, tesselação de árvores e a
opção de resolução volumétrica sem limite. Não se sabe quais já estavam
nesses valores nas cenas reais. Os efeitos podem perder detalhes, sobretudo
na vegetação e na névoa. Não houve redução da distância, das densidades,
da resolução de saída ou do nível de textura. Mantidos os shaders Combined,
a curva SDR, a luz principal, o detiling CPU, o limiar de 64 listas, a fila
direta, os marcadores, a proteção RT e o teto de 20 FPS.

O FSR já fazia a etapa de nitidez na 1. A 40 eleva o parâmetro sem outra
passagem de imagem. Pode acentuar ruído e serrilhado. A 41 usa cerca de
12,2% mais pixels internos após o arredondamento em blocos de 16. Pode
custar FPS e VRAM. A 42 controla as mudanças nos efeitos da 40.

Na referência de 20h24, 18 intervalos deram medianas de 72,0 ms por
quadro, 13,15 ms de preparação e 51,7 ms reportados na GPU. Os tempos
podem se sobrepor. Para 20 FPS, o orçamento é de 50 ms. Não há medição
da 2.2 em jogo.

### Como medir

1. Abrir o iniciador, clicar em Atualizar e selecionar 40 manualmente.
2. Esperar 30 s após carregar e repetir o trajeto do posto até a ponte
   por dois a três minutos. Observar placas, cabos, brilho nas bordas,
   vegetação, sombras e neblina. Evitar passar parte do teste no mapa.
3. Fechar pela janela normalmente e verificar logs/ham-22-balance22-*.summary.json.
   Confirmar engine_build HAM-Lite-2.2, relay.limit 64, indirect_profile_loaded
   combined, fsr_max_render e effects_at_start. Cada efeito reconhecido traz
   o valor escrito e o valor anterior no primeiro bloco de configurações.
   Não equivale a provar que um passe ficou mais barato ou mudou na tela.
4. Comparar present_fps, reports_at_least_20fps, median_draws, duração,
   pausas e remoção de dispositivo em trajetos parecidos. Testar 41 se
   a imagem continuar imprecisa e houver margem de desempenho. Usar 42
   para investigar perdas de qualidade nos efeitos da 40.

### Arquivos e isolamento

Backup HAM-backup-stable-before-22.zip verificado com 70 arquivos.
Cargo.toml separa o build. crates/larp-game/src/settings.rs expõe cinco
opções existentes e crates/larp-hle/src/settings.rs aceita apenas escolhas
nomeadas dessas opções. Nenhum novo endereço foi incluído. O teste
em crates/larp-gpu/src/fsr/history_tests.rs cobre as duas resoluções.
scripts/ham_panel.py, ham_profiles.json e ham_cpu.py selecionam o motor.
scripts/ham_metrics.py e ham_cpu.py registram os efeitos e a mediana de
desenhos. Os testes correspondentes estão em scripts/tests/test_ham_window.py,
test_ham_metrics.py e test_ham_cpu.py. Nenhum porte adicional do upstream.

### Validação da 2.2 sem abrir o título

- Build otimizado ham22 em 6min43s. SHA-256 de vodka.exe
  `5535f79277ec0539218a56e8280eed60a32e63ecb1eb57a6e38e69540281bcf0`.
  As quatro DLLs de origem tiveram assinaturas válidas e as cópias foram
  comparadas por hash. O linker informou a criação de vodka.lib e vodka.exp.
  O Cargo precisou copiar arquivos incrementais quando não pôde criar links.
- Check de todos os alvos e 1.366 testes Rust passaram. Dos 37 ignorados,
  13 passaram separadamente na GTX 1650. Restam 24, inclusive o detiling
  GPU intermitente que segue desativado nos perfis novos. A validação em
  memória sintética conferiu os cinco campos de efeitos e os bytes vizinhos.
- Na recuperação de histórico FSR a 0,2 de nitidez, os dois quadros de
  controle diferiram do reset explícito em 2.559 e 2.835 pixels RGB a
  640×368, e 2.551 e 2.905 a 688×384. Após recuperação, zero diferenças.
  Os 50 ms são entrada do ensaio. O diagnóstico D3D12 e 300 passagens
  sintéticas a 720p sem FSR e RT também passaram.
- 35 testes Python passaram. Verificados 42 conjuntos de 113 arquivos,
  atualização com a 1 selecionada, lançamento simulado, caminho salvo,
  ID do novo motor e seleção da 40. Os 39 perfis anteriores e os ajustes
  comuns coincidem com o backup. O hash do motor ham21 permanece igual.
  A releitura das sessões 31, 33 e 38 preservou as métricas anteriores.

## Testes manuais da 2.1 em 16/12

Referência escolhida pelo usuário em 16/12/2026 após o teste das 20h24
na 38, salva em **1 — Estável 16/12/2026**. Mesma configuração da 38,
com a antiga 1 em 39. O botão Atualizar preserva a seleção. O perfil 31
permanece como controle da fila. Evitar repetir 33 por ora.

| Perfil | Início | FPS | Segundos medidos | Pico de listas | Encerramento |
|---|---|---:|---:|---:|---|
| 31 | 20h11 | 11,41 | 125,990 | 96 | Janela fechada, suspensão incompleta, sem remoção |
| 33 | 20h21 | 11,92 | 23,405 | 130 | Queda relatada e 0x887A0006 |
| 38 | 20h24 | 14,33 | 93,186 | 98 | Janela fechada, suspensão incompleta, sem remoção |

Na 38, cinco pausas de 200 ms ou mais entre 20h25min41s e 20h26min04s,
máxima de 1,1 s. Última leitura da placa de 3.595 MiB. Nenhum dos 18
intervalos elegíveis sustentou média de 20 FPS. O vídeo de 27 s mostra
a picape na ponte sem congelamento prolongado visível. Sem sincronização
exata da câmera com o registro. A sessão não isola a causa da melhora.

Na 33, às 20h22min55s, o relay esperou 5.827 ms pela fence gráfica
10663. Ambas as leituras de conclusão retornaram u64::MAX. Às
20h22min59s o motor reportou 4 submissões e 98 listas, sem falha de
página registrada. Submissão 9885, lista 21, Dispatch 156/249,
40×23×1, base 0, compute 0c028454b58543f0. O arquivo stripped_gone.rs
associa o hash a CS_ShadowUnifiedClearRaster. O comando 154 no mesmo
intervalo entre barreiras usou 07f451a14b13fecb. O marcador localiza a
interrupção, sem provar qual comando causou a falha. A queda também
ocorreu com detiling CPU e bem menos de 256 listas reportadas.
As durações não permitem concluir ganho de FPS com 96 listas.

## O que aconteceu na opção 18

O usuário relatou uma partida fluida a 10–12 FPS depois de remover o MSI.
O registro das 19h53 confirma a média de 11,54 FPS. Às 19h58min02s o
Windows registrou nvlddmkm 153. Às 19h58min09s o motor registrou perda do
dispositivo 0x887A0006. Não há horário confiável do clique de fechar.
Não é possível afirmar que houve um crash visível durante a partida ou
que o MSI causou ou resolveu o problema.

O cabeçalho light20 e o identificador do processo confirmam HAM-Lite-1.5.
A opção 18 usa target/ham15/vodka.exe. A 28 usa target/ham19/vodka.exe.
O cargo build --release manual gerou target/release/vodka.exe, que esses
dois perfis não executam. Seu SHA-256 começa com E71D2CDCB7A14BFA.
O host.rs manual diferia de host.rs.backup exclusivamente pelo 256 → 64.

## Histórico de 16/12/2026 em horário local

| Início | Perfil | FPS por apresentações | Segundos medidos | Pausas ≥200 ms | Listas na falha | Dispatch |
|---|---|---:|---:|---:|---:|---|
| 17h57 | 27 | 11,36 | 120,6 | 18 | 269 | 695/715 |
| 18h05 | 28 | 9,46 | 166,6 | 4 | sem remoção | — |
| 18h16 | 18 | 11,83 | 105,6 | 3 | 263 | 396/411 |
| 19h23 | 28 | 14,74 | 15,5 | 2 | 273 | 1/4 |
| 19h26 | 28 | 13,63 | 187,1 | 4 | 283 | 1/4 |
| 19h31 | 18 | 12,37 | 15,5 | 1 | 271 | 458/473 |
| 19h53 | 18 | 11,54 | 188,9 | 4 | 273 | 317/332 |

As sete sessões tiveram zero intervalos elegíveis com média de 20 FPS.
O filtro exige 2.000 desenhos por quadro. Os percursos e as durações
diferem. A medição das 19h53 terminou com última leitura de 4.102 MiB
na placa. O mínimo de 70 MiB livres na RAM ocorreu às 19h54min43s.
Perto do evento do driver havia 1.446 e 1.457 MiB livres. Existe pressão
de memória, mas o mínimo de RAM não coincidiu com a falha.

## Hipóteses e auditoria

**Causa raiz ainda em aberto.** Nas quatro sessões das 19h, o evento
153 precedeu a remoção em cerca de sete segundos. Havia 12 submissões
reportadas, sem falha de página registrada. A contagem inclui trabalho
que pode ter terminado antes da remoção. Não prova 12 submissões bloqueadas.
O número de listas oscila em torno do antigo limiar porque o envio de
um lote é indivisível e o teste do limite vem depois dele.

Na 18 o DRED apontou três vezes para um Dispatch a 15 comandos do fim.
Na 28 as duas listas curtas das 19h incluem os pipelines de compute
577248728544d74b e 09a73f5bcb3ee2e8. Não havia marcador que vinculasse
um dos dois ao comando. Na 27 havia marcador 8cb27ccf2d50c606. A última
operação observada não é necessariamente a origem da falha.

O relay lê as fences das duas filas. landable respeita o prefixo concluído,
inclusive nas escritas intercaladas. O relay solta a trava da fila antes de
aguardar o evento. relay_land consulta GetDeviceRemovedReason antes de
processar os voos, pois uma fence pode parecer concluída após a remoção.
Os envios retêm listas, referências de recursos, intervalos de cópias e
leituras pendentes. FINISHED é publicado após o trabalho de conclusão.
O lander recicla listas já entregues. O limite não mede bytes, listas já
entregues aguardando reciclagem ou toda a memória usada pelo driver.

Não foi comprovado deadlock, corrida ou reutilização antecipada. A 18
registrou compute assíncrono habilitado. A 28 usa segunda fila direta e
listas separadas, sem combinação de barreiras entre listas. Falhas nos dois
caminhos não isolam regressão nessas mudanças, no shader Interior ou no
cache. O teste 38 separa o tipo de fila mantendo o restante da 31.
Preservados o protocolo de fences, as barreiras e a proteção RT. A v0.7.3
local ainda usa 256 e a mesma regra de prefixo. Nenhum novo porte de
detiling, orçamento indireto ou descritores foi misturado a este ensaio.

## Implementação e reversão

- Cargo.toml adiciona um perfil isolado ham21 que herda release.
- crates/larp-gpu/src/host.rs lê LARP_LATE_MOST uma vez por processo.
  Aceita 32, 64, 96, 128 e 256. Ausência ou entrada inválida usa 64.
  A espera termina abaixo do limiar. A cópia interna de apresentação
  entra na contagem, mas não recebe uma espera adicional. As janelas
  registram pico, ativações da condição e tempo de espera. Uma espera
  de fence do relay de pelo menos 200 ms registra fila, alvo e leituras
  após a espera. Uma falha antes do relatório pode truncar a última janela.
- crates/larp-gpu/src/draw.rs marca Dispatch direto do título no motor
  otimizado, inclusive cada parte de uma grade dividida, com grupos XYZ,
  base X e nome do pipeline. HAM_DISPATCH_MARKERS=1 requer DRED ativo.
  Não cobre todo trabalho interno ou indireto. Marcadores podem custar FPS.
- scripts/ham_metrics.py e scripts/ham_cpu.py registram no resumo os campos
  engine_build, relay, removal_queue e, quando identificáveis, compute_shader,
  groups e base_x em partial_command. Não exportam texto livre dos marcadores.
- scripts/ham_panel.py e scripts/ham_profiles.json selecionam o executável
  por perfil. scripts/tests/test_ham_cpu.py, test_ham_metrics.py e
  test_ham_window.py verificam o caminho, a leitura dos dados e a seleção.
- Backup HAM-backup-v20-before-relay21.zip verificado, 68 arquivos.
  Para voltar ao motor anterior, escolher 18 ou 28. O limite 256 no
  motor novo não equivale a voltar à versão anterior. Preservados o
  release manual, os BATs, os saves, os caches do título e o TDR.
- .gitignore exclui o backup manual da raiz. AGENTS.md e os dois
  relatórios registram a entrega.

## Validação sem executar o jogo

O build otimizado levou 7min06s. SHA-256 de target/ham21/vodka.exe
`c03a286ad34766c789f9f3a49d80d7564f6c101a5090c747f490896796c8ef39`.
Conferidos identificador HAM-Lite-2.1, quatro assinaturas e hashes das
cópias dos runtimes locais, incluindo licenças. O caminho selecionado foi
testado com criação simulada do processo, sem abrir o jogo.

- Cargo check passou. A suíte Rust aprovou 1.364 testes, com 35 ignorados
  e sem duplicar o subprocesso HLE. Os três testes novos verificam limites,
  ultrapassagem por lote e ordem de conclusão entre duas filas. O Cargo
  copiou arquivos incrementais onde não conseguiu criar links físicos.
  O linker informou a criação de vodka.lib e vodka.exp.
- Dos 35 ignorados, 12 foram executados separadamente na GTX 1650.
  Todos passaram na repetição completa, incluindo FSR, sincronização,
  buffers, descritores e leituras. Restaram 23 ignorados. **Um dos 12
  teve falha intermitente** na primeira rodada e em 2 de 20 tentativas
  isoladas. Em gpu_matches_cpu_detile_byte_for_byte, textura sintética
  1024×1024, 8 B, swizzle 10, linha 81, byte 121 (índices de base zero),
  a leitura retornou 0 em vez de 64. O teste inclui upload, shader,
  cópias e leitura de volta. Ele não identifica sozinho o estágio com
  defeito nem prova falha física ou ligação com o erro 0x887A0006.
  Oito testes de reorganização de texturas na CPU passaram em 20 rodadas
  cada. Usar a CPU pode aumentar o tempo de preparação.
- Diagnóstico no executável final passou em D3D12, SM 6.6, Enhanced
  Barriers e FSR. RT Tier 0. O benchmark completou 300 passagens
  sintéticas em 1280×720 sem FSR ou RT. Não mede FPS de jogo.
- Passaram 33 testes Python, incluindo o EXE com --check. Conferidos os
  38 perfis, seus 113 arquivos por conjunto, caminho salvo, igualdade
  dos 30 anteriores e atualização simulada com 18 selecionada.

## Procedimento de referência da 31

1. Abrir HAM-VODKA-Lite.exe ou clicar em Atualizar. Conferir v2.1 e
   selecionar **31 — Listas 64**. Atualizar mantém a seleção anterior.
2. Aguardar 30 segundos depois do carregamento. Passar pelo corredor,
   alternar a luz, dirigir pela mesma rua e pela ponte por três minutos.
   Se ocorrer uma falha, não é preciso insistir. Anotar se o congelamento
   veio antes ou depois do comando de fechar. A gravação é opcional.
3. Fechar normalmente. Conferir em logs/ham-21-relay64-*.summary.json
   engine_build igual a HAM-Lite-2.1, relay.limit 64, peak_lists, hits,
   wait_us, removal_queue, partial_command e present_fps. O cabeçalho
   do log deve conter engine ham21, detile_gpu 0 e late_most 64.
   A média alvo é 20 FPS com 50 ms por quadro, ainda não demonstrada.

| Opção | Limiar | Comparação |
|---|---:|---|
| 31 | 64 | Imagem da 18, texturas elegíveis reorganizadas na CPU |
| 32 | 32 | Mais contenção da fila |
| 33 | 96 | Menos contenção |
| 34 | 128 | Menos contenção |
| 35 | 256 | Controle no limiar original, mesmo motor da 31 |
| 36 | 64 | Conjunto visual e opções da 28 com detiling GPU |
| 37 | 64 | Troca apenas o detiling da 31 para GPU |
| 38 | 64 | Troca apenas compute da 31 para segunda fila direta |

Comparar 31 com 35 para isolar o limiar. A comparação com 18 também
muda o motor e os marcadores. A opção 37 é um controle experimental,
de prioridade menor devido à divergência intermitente. A primeira rodada
precisa apenas da 31. Nenhum perfil foi comprovado estável em jogo.
