# HAM-VODKA-Lite

## Objetivo e ambiente

O fork JefterAA/HAM-VODKA-Lite parte de skuza-oss/vodka v0.7.0 (`ad61e45`).
O alvo de teste é Windows 11 x64, i5 de 10ª geração com 12 processadores
lógicos, GTX 1650 de 4 GB, 16 GB DDR4, Rust 1.98.1 e Visual Studio 2022.
Priorizar a iluminação dentro e fora da casa, manchas roxas/brancas e tempo
por quadro. Investigar a água em blocos depois. A meta de 20 a 30 FPS
depende de medição no jogo. A placa não oferece o DXR 1.1 exigido por
parte da renderização. Não desativar a proteção contra estruturas RT ausentes.

## Regras de trabalho

- Conferir `git status -sb` e preservar mudanças locais antes de editar.
  Trabalhar em branch própria. Manter a main e o perfil anterior intactos.
  Não publicar, enviar arquivos ou fazer push sem autorização.
- Usar apenas arquivos de teste autorizados, dependências travadas e
  runtimes verificados. Não versionar executáveis, arquivos do título,
  capturas, dados pessoais, logs, backups, caches ou saves.
- Comparar o código upstream antes de portar alterações. Registrar quais
  trechos foram incorporados. Não misturar layouts de descritores entre versões.
- Manter o BAT anterior para comparação. Não limpar caches nem alterar os
  saves para obter números melhores. Registrar erros e testes ignorados.

## Teste 2.2 em 16/12/2026

Manter a 1 como padrão em ham21 e o título fechado para o teste do usuário.
Após Atualizar escolher 40 Equilíbrio 2.2. Ela herda a 1, usa ham22 com
FSR 0,50 e nitidez 0,2, reduz sombras da grama e qualidade da volumetria
e da luz volumétrica, desliga sombras de partículas, resolução volumétrica
sem limite e tesselação de árvores. A 41 troca somente a escala para 0,54.
A 42 testa a nitidez da 40 com os efeitos da 1. Conferir effects_at_start,
fsr_max_render e median_draws no resumo. Ver RELATORIO-FINAL.md.

Backup HAM-backup-stable-before-22.zip verificado. Definir VODKA_BUILD_ID
como HAM-Lite-2.2 e usar cargo build --profile ham22 --frozen -p larp -j 4.
Runtimes locais verificados de ham21. Repetir os comandos de check, teste
e Python da 2.1. Para os dois novos testes de FSR, usar LARP_FSR_PATH
apontando para target/ham22/fsr e HAM_D3D12_DEBUG=0. Executar cada teste
em processo separado com cargo test --frozen -p larp-gpu --lib seguido de
fsr::history_tests::ham22_balance_720p_history ou
fsr::history_tests::ham22_detail_720p_history e -- --ignored --exact --nocapture.

Passaram check, 1.366 testes Rust com 37 ignorados, mais 13 desses na
GTX 1650. Restam 24 ignorados. Passaram 35 testes Python, diagnóstico
e 300 passagens sintéticas. Sem jogo. Os 39 perfis anteriores, opções
comuns e hash do executável ham21 foram conferidos e preservados.

## Referência de estabilidade em 16/12/2026

Preservar a opção 1 Estável 16/12/2026 (stable161226), cópia da 38
Direta 64, escolhida pelo usuário. Nova abertura seleciona 1. Atualizar
mantém a seleção anterior. A antiga 1 Sombras e reflexos passou a 39
com o ID combined. Perfis 2 a 38 intactos. Não alterar os ajustes comuns
sem verificar a referência. Backup HAM-backup-before-stable-20261216.zip.
Motor ham21, detiling CPU, segunda fila direta, limiar 64, Combined.
Teste das 20h24 sem remoção da GPU, 14,33 FPS em 93,186 s elegíveis,
5 pausas registradas e aviso de suspensão ao sair. Conferidos os 39
perfis e 33 testes Python. Sem alteração de motor ou shader nesta etapa.

## Versão experimental 2.1 em 16/12/2026

Manter o jogo fechado para o teste manual. Priorizar estabilidade.
Abrir HAM-VODKA-Lite.exe e selecionar 31 Listas 64 após Atualizar.
O botão mantém a seleção anterior. Perfis 31–38 usam target/ham21,
18 usa ham15 e 28 usa ham19. Nenhum deles usa o release manual.
Ler RELATORIO-FINAL.md antes de interpretar a sessão das 19h53 ou
atribuir a melhora percebida à remoção do MSI. Houve erro na saída
do processo, sem horário confirmado do clique de fechar.

LARP_LATE_MOST controla o limiar após um lote inteiro. Opções 31 a 35
usam respectivamente 64, 32, 96, 128 e 256 com a imagem da 18 e detiling
CPU. HAM_DISPATCH_MARKERS=1 com DRED hw marca os despachos diretos.
Os resumos incluem o build observado, o pico e a espera do relay e, se
disponíveis, o shader, o tamanho da grade e a base X. O pico pode passar
do limiar. Não antecipar FINISHED nem soltar buffers antes das fences.

~~~powershell
$env:VODKA_BUILD_ID = 'HAM-Lite-2.1'
cargo build --profile ham21 --frozen -p larp -j 4
cargo check --workspace --all-targets --frozen -j 2
cargo test --workspace --lib --bins --frozen --no-fail-fast -j 2
python -B -m unittest scripts.tests.test_ham_window scripts.tests.test_ham_cpu scripts.tests.test_ham_indirect scripts.tests.test_ham_lite scripts.tests.test_ham_launcher scripts.tests.test_ham_metrics
~~~

Backup HAM-backup-v20-before-relay21.zip de 68 arquivos conferido.
Build, check, 1.364 testes Rust e 33 Python passaram. Dos 35 ignorados
na suíte, 12 foram testados separadamente na placa, com uma divergência
intermitente de um byte no detiling, reproduzida em 2 de 20 repetições.
Não remover a comparação exata. Oito testes da CPU passaram em 20 rodadas.
Diagnóstico e benchmark sintético de 300 passagens passaram. Sem medição
nova em jogo. Nenhum ganho de FPS ou de estabilidade foi demonstrado.

## Versão experimental 2.0 em 16/12/2026

Manter o jogo fechado para o usuário testar. Após o teste da 27, a
abertura do HAM-VODKA-Lite.exe seleciona 28 Leve 2.0. Atualizar preserva
a seleção anterior. Se necessário, escolher 28 manualmente.
Backup HAM-backup-v20-before-default28.zip verificado. Oito testes de
janela passaram, inclusive --check. Confirmado que somente o modo DRED
muda entre as configurações de execução da 27 e da 28.
Aguardar 30 s após carregar, observar o chão e o corredor, alternar
a luz e percorrer a mesma rua por dois minutos. Verificar nos logs
ham-20-lite20 o resumo, inclusive indirect_profile_loaded (interior),
present_fps, pausas, RAM, pressão e partial_command em caso de falha.

Na 27 das 17h57, 11,36 FPS em 23 intervalos, 18 pausas de pelo menos
200 ms, última leitura de 4.008 MiB na placa e mínimo de 94 MiB de RAM
livre. DRED registrou 0x887A0006 em Dispatch 695/715, compute
8cb27ccf2d50c606. O vídeo termina em movimento. A ordem entre o pedido
de fechamento e a falha é desconhecida. O marcador não estabelece causa.

Na 1.9 opção 23 das 17h40, 36 intervalos em 190,185 s deram 13,46 FPS
por apresentações. Nenhum atingiu 20 FPS. Houve 29 pausas de pelo menos
200 ms. A maior, 5.970,1 ms, incluiu 5.403,6 ms em thin_wait_ms.
RAM mínima de 142 MiB e última leitura de vídeo de 4.121 MiB, pressão 4.
O vídeo mostra piso azul, saída muito clara e congelamento por volta de
39 s. Às 17h47min20s, 0x887A0006 em Dispatch, 36/78 sem marcador.
Não foi identificado um shader de compute comum às quatro listas
parciais comparadas da 1.6, 1.8 e 1.9. Causa em aberto.

- 27 usa listas separadas e DRED com marcadores, sem tempos detalhados
  da placa. Mantém proteção RT, 720p, FSR 0,50 e teto de 20 FPS.
  O limiar de colocação de cópias elegíveis passa de 80% a 75%.
  A retenção de páginas cai de 64 para 32 MiB e o cache de descompressão
  de 96 para 64 MiB. Pode aumentar tráfego, recomissões e descompressão.
  O consumo total da placa continua sem teto rígido.
- 28 troca apenas DRED para hw. Comparar FPS com 27. A 29 parte da 28
  com FSR 0,58 para avaliar serrilhado. A 30 parte da 28 com o shader
  Combined anterior para comparar iluminação.
- Mesmo motor ham19, sem porte ou recompilação Rust. Interior reduz o
  excesso de azul na luz indireta atual, com máscara de rugosidade na
  reflexão e reforço das sombras difusas antes da mistura temporal.
  Pode desbotar azuis legítimos e não recupera luz ausente.
  Apenas 34fb51b8a0312e82.compute.dxil difere de Combined entre 113
  arquivos, SHA-256 c3721186894aad217f67384b179ed530c19929b6892711fd922a234f42fd28d3.

Backup HAM-backup-v19-before-v20.zip com 65 arquivos conferidos.
Executar python -I -B scripts/ham_temporal.py --v20. Foram mantidas 45
operações de textura rastreadas. Com as DLLs verificadas da ham19 em
target/ham20, compilar ham_pipelines.cpp e ham_sky.cpp como na 1.9
mudando destino para ham20. Na GTX 1650, --interior criou 64 pipelines.
O teste de cor inicialmente divergiu em 1.626 amostras por igualdade
exata na divisão por 15. Com tolerância absoluta de 1e-7 nos canais
especulares preservados, 29.440 amostras passaram. A suíte Python
detectou ID light20 duplicado. Corrigido para lite20 na 28. Passaram
30 testes sem ignorados, incluindo recarga, --check e lançamentos
simulados. Conferidos caminho, arquivos dos 30 perfis, 26 anteriores
inalterados e git diff --check. Sem execução do título. Estabilidade,
qualidade, memória e FPS em jogo ainda precisam de medição.

## Versão experimental 1.9 em 16/12/2026

Manter o jogo fechado durante a preparação. No iniciador, Atualizar
mantém o perfil selecionado. Selecionar 23 manualmente após recarregar.
Ao abrir o iniciador do zero, 23 é o padrão. Os modos 1 a 22 continuam
disponíveis. Backup HAM-backup-v18-before-clarity19.zip com 62 arquivos
e HAM-backup-v19-before-ports.zip com oito, ambos verificados.

- 23 Equilíbrio mantém a escala FSR 0,50 em 720p e nitidez 0,1.
  Usa a nova curva SDR Clear e suavização seletiva nas diagonais.
  Mantém Combined, proteção RT, seis threads e teto de 20 FPS.
- 24 Detalhe troca apenas a escala para 0,58. Pode custar FPS e VRAM.
- 25 Diagnóstico usa DRED completo e tempos por passe. Além do custo
  dos marcadores, o modo completo força a separação das listas.
- 26 Controle repete 23 com a curva SDR antiga, sem a suavização.

Começar com 23. Aguardar 30 s após carregar. Observar piso e corredor,
alternar a iluminação e dirigir pela mesma rua por dois minutos.
Comparar 24 se a distância estiver ilegível, 26 para medir o filtro,
25 se houver falha de dispositivo. Usar os logs ham-19 e o resumo local.
O campo sdr_correction_mode registra o passe observado. worst_pause_ms
traz os tempos da maior pausa registrada. As esperas podem se sobrepor.
O teto de 20 FPS representa 50 ms por quadro. O desempenho real, o uso
de memória e a estabilidade ainda dependem de um teste do usuário.

### Origem e limites

- VODKA 0.7.6, skuza-oss/vodka em 0f331e0875b1fec4acfb663a098a4d4bd7bc0fdc,
  crates/larp-gpu/src/host.rs. Portado o cache de cópias já retidas com
  64 conjuntos de duas posições e ampliado de oito para 32 o cache de
  uso recente de texturas. As duas posições são limpas junto com a lista.
  O mapa de referências continua mantendo os objetos vivos. Não trocar
  o layout de descritores nem os binários de shaders entre as bases.
- LARP More Better 0.6.2, repositório git.gtahub.st/larp-more-better/larp-more-better
  em 309fb14f1f04b6bb8eaf60e21508e3e35cb0a3e3, larp-game e larp-hle
  em settings.rs. Adaptada a escolha de desativar tesselação de árvores
  no início. Usado o campo já existente na base local, com variável
  HAM_TREE_TESSELLATION=0 nos quatro perfis. A opção tem precedência
  durante a sessão. Pode reduzir detalhes das árvores. O preset de 6 GB
  pressupõe DLSS a 1080p. Não foi importado. O repositório foi lido
  em cópia Git bare isolada, sem executar scripts ou binários externos.
- Na 1.8 o registro de subrender indica async compute off para o título,
  mas queues.rs registrou fila COMPUTE ativa no host. Na 1.9, definir
  LARP_ASYNC_COMPUTE=0 usa listas DIRECT também na segunda fila.
  Isso não equivale a LARP_ONE_QUEUE=1. Retomado o agrupamento de listas
  quando permitido e elevado o limite de registro de pausas de 65 ms
  para 200 ms. O resumo já usava o corte de 200 ms. Não comparar a
  contagem bruta de linhas dos dois logs.
- HAM_SDR_CURVE=2 aplica ganho RGB comum aos tons baixos e mistura
  até 42% da média dos quatro vizinhos conforme o contraste nos dois
  eixos. Apenas na cena SDR elegível, antes da interface separada.
  Pode suavizar detalhes ou realçar ruído. Não recompõe geometria,
  oclusão DXR ou detalhes ausentes na renderização interna.

### Validação da 1.9 sem o jogo

Usar o PowerShell x64 de desenvolvimento com SDK 10.0.26100.0.
Copiar D3D12 e fsr com as licenças de ham18 após validar assinaturas e
comparar os hashes das cópias. Não apagar caches.

~~~powershell
$env:VODKA_BUILD_ID = 'HAM-Lite-1.9'
cargo build --profile ham19 --frozen -p larp -j 4
cargo check --workspace --all-targets --frozen -j 2
cargo test --workspace --lib --bins --frozen --no-fail-fast -j 2
$env:HAM_D3D12_DEBUG = '0'
$env:HAM_SDR_CURVE = '2'
$env:HAM_TREE_TESSELLATION = '0'
$env:HAM_STRICT_LISTS = '0'
$env:LARP_DROP_UNBUILT_RT = '1'
$env:LARP_D3D12_DRED = 'hw'
$env:LARP_ASYNC_COMPUTE = '0'
$env:LARP_SUBMIT_AHEAD = '0'
$env:LARP_FSR_PATH = (Resolve-Path target/ham19/fsr).Path
python -B -c 'from pathlib import Path as P; p=P("crates/larp-gpu/src"); s=(p/"planes.rs").read_text("utf8").split("include_str!(\"ham_sdr.hlsli\"), r#\"")[1].split("\"#);")[0]; P("target/ham19/planes.hlsl").write_bytes((p/"ham_sdr.hlsli").read_bytes()+s.encode())'
fxc /WX /O3 /T vs_5_0 /E corner /Fo target/ham19/corner.cso target/ham19/planes.hlsl
fxc /WX /O3 /T ps_5_0 /E texel /Fo target/ham19/texel.cso target/ham19/planes.hlsl
cl /nologo /std:c++17 /EHsc /W4 /WX /Fo:target\ham19\ham_present.obj /Fe:target\ham19\ham_present.exe scripts\tests\ham_present.cpp d3d11.lib d3dcompiler.lib
.\target\ham19\ham_present.exe
cl /nologo /std:c++17 /EHsc /W4 /WX /Fo:target\ham19\ham_sky.obj /Fe:target\ham19\ham_sky.exe scripts\tests\ham_sky.cpp d3d11.lib d3dcompiler.lib
.\target\ham19\ham_sky.exe
~~~

- O teste de bordas falhou em 249 amostras com a expressão simétrica
  de sinal oposto que o FXC simplificou incorretamente. Usar entradas
  independentes e comparar ambas a uma referência CPU em precisão dupla.
  Dez diferenças de arredondamento em igualdade exata. Com erro absoluto
  menor que 0,000001, passaram as 21.248 verificações na GTX 1650.
- O D3D11 recusou o bytecode 5.1 no teste da cena completa. Recompilado
  em 5.0 no teste, com ambos os estágios 5.1 também compilados para o
  motor. A primeira tentativa baseada em derivadas não suavizou a diagonal
  de teste. A versão final usa deslocamentos explícitos, sem depender de
  derivadas. Em três imagens sintéticas de 1280×720, a passagem sem filtro
  preservou todos os pixels. A faixa cinza de 26 passou a 39 na curva
  anterior e 55 na nova, preto 0 e branco 242 em ambas. A nova versão
  suavizou 1.438 pixels junto à diagonal. Esse teste não mede o FPS.
- Com LARP_SUBMIT_AHEAD=1, o teste de espera entre filas falhou porque
  o produtor ainda não havia sido submetido na verificação síncrona.
  Mantido em 0 nos quatro perfis. A espera passou também em dez repetições
  com LARP_DEFER_LISTS=0 apenas no processo do teste. Isso não confirma
  a origem do erro de dispositivo no jogo.
- Cargo check e 1.361 testes Rust passaram na suíte de bibliotecas e
  binários, sem duplicar o subprocesso de um teste. Dos 35 ignorados,
  12 passaram isolados na placa, total de 1.373 aprovações distintas.
  Restam 23, nas mesmas categorias da 1.8. Os 74 testes de criação
  de pipelines dos conjuntos já usados pela 1.8 passaram.

O executável final ham19 tem SHA-256
`45B7C9FFB1AE94D4FDBB55CEE95AB732484E91D550AA451BF4F6F1FE75A20A20`.
Build frozen aprovado com aviso de criação de vodka.lib e vodka.exp.
O cache incremental usou cópias quando não conseguiu criar hard links.
Quatro DLLs com assinaturas válidas e cópias idênticas às de ham18.
Diagnóstico D3D12 e FSR aprovado, 300 passagens sintéticas em 720p.
Passaram 29 testes Python e conferência dos 26 perfis. Configurações dos
22 perfis anteriores e BATs iguais aos do backup. Executável ham18 com
hash original. Nenhuma execução do título nesta validação.

### Sessão 1.8 opção 21 de 16/12 às 17h11min12s

O usuário relatou 10 a 12 FPS, casa escura e pixelização persistente.
24 intervalos elegíveis somaram 127,63 s, média de apresentações
11,12 FPS e mediana de 86,35 ms por quadro. Nenhum intervalo com média
de 20 FPS. FSR máximo 640×368 e Curve registrado. Sete pausas de pelo
menos 200 ms, a maior às 17h16min22s com 6.389,3 ms, 6.343,0 ms em
gpu_wait_ms e 20,7 ms em thin_wait_ms. Todas as 64 amostras de RAM
no trecho ficaram abaixo de 2 GiB, mínima 429 MiB e mediana 918,5 MiB.
Última amostra de VRAM 4.162 MiB, pressão 4. Às 17h18min03s, remoção
0x887A0006, Dispatch 120/190 sem marcador e sem falha de página
registrada pelo DRED. Sem identificação segura do shader ou da causa.

## Versão experimental 1.8 em 16/12/2026

Última orientação do usuário nesta rodada, manter o jogo fechado.
O usuário fará o teste. Para reproduzir, abrir HAM-VODKA-Lite.exe,
conferir v1.8 e escolher **21 Cidade 1.8**. Uma abertura nova seleciona
21. Atualizar mantém a seleção anterior. Usar **22 Diagnóstico 1.8**
se houver nova falha. Os marcadores completos podem custar FPS.
Para comparar o motor anterior com as mesmas opções gráficas, usar 19.

O teto é 20 FPS, ou 50 ms por quadro. Saída 1280×720 com FSR 0,50 e
nitidez 0,1, texturas dois níveis abaixo, distância 20%, pedestres 25%
e trânsito 40%. A resolução interna reduzida ainda pode causar serrilhado
e objetos podem surgir perto da câmera. Mantidos filtros Combined, curva
SDR, seis threads, GPU detiling, proteção RT e listas separadas da 1.7.
Sem geração de quadros. Não houve mudança dos arquivos do título.

No teste manual, aguardar 30 s depois do carregamento, observar parede e
piso, alternar a luz do corredor e percorrer a mesma rua por dois minutos.
Fechar normalmente. Conferir os arquivos ham-18-city18 em logs, inclusive
o .summary.json. Usar present_fps, reports_at_least_20fps, present_seconds,
pausas e RAM disponível para comparar percursos semelhantes. O contador
de pausas inclui somente os quadros lentos registrados e filtrados.
O último valor de VRAM é uma amostra, sem garantia de coincidir com o pico.

### Alterações e origem

- Backups locais HAM-backup-v17-before-concurrency.zip com 18 arquivos e
  HAM-backup-v18-before-cache.zip com cinco, ambos verificados. Manter
  ham17 e os BATs antigos intactos. Não publicar artefatos, backups ou logs.
- Da v0.7.3, 8ae22b0, em shadow.rs e host/sweepfree.rs, permitir consultas
  simultâneas às janelas de cópias de memória. Reservar fora da trava
  exclusiva, serializar criações e conferir novamente o intervalo e a
  propriedade antes de publicar. Detectar sobreposições de janelas longas.
  Filtrar candidatos ociosos sob leitura e verificar referências novamente
  sob escrita. Agrupar a liberação das cópias retiradas na mesma varredura,
  respeitando a conclusão dos envios. Manter o layout local de descritores.
- A primeira execução do workspace falhou no teste com oito threads
  convertendo o mesmo conteúdo, erro 5 do Windows em larp-pipeline.
  Portado cache.rs da v0.7.3. Se a publicação falhar, aceitar o resultado
  de outra thread somente quando todos os bytes coincidirem. Os testes
  confirmam a rejeição de conteúdo divergente e a limpeza de temporários.
  Essa falha de teste não identifica a causa da remoção do dispositivo.
- O iniciador mostra o código de falha da GPU quando disponível e a
  quantidade de pausas registradas de pelo menos 200 ms ao exibir os FPS.

### Verificações sem iniciar o título

Usar PowerShell de desenvolvimento x64 do VS 2022. Conferir as assinaturas
das quatro DLLs e os hashes ao copiar D3D12 e fsr com as licenças de
target/ham17 para target/ham18. Os testes de GPU precisam da GTX 1650.

~~~powershell
$env:VODKA_BUILD_ID = 'HAM-Lite-1.8'
cargo build --profile ham18 --frozen -p larp -j 4
cargo check --workspace --all-targets --frozen -j 2
cargo test --workspace --lib --bins --frozen --no-fail-fast -j 2
$env:HAM_D3D12_DEBUG = '0'
$env:HAM_STRICT_LISTS = '1'
$env:LARP_DROP_UNBUILT_RT = '1'
$env:LARP_D3D12_DRED = 'hw'
$env:LARP_FSR_PATH = (Resolve-Path target/ham18/fsr).Path
cargo test --frozen -p larp-gpu --lib fsr::history_tests:: -- --include-ignored --test-threads=1 --nocapture
cl /nologo /std:c++17 /EHsc /Fo:target\ham18\ham_pipelines.obj /Fe:target\ham18\ham_pipelines.exe scripts\tests\ham_pipelines.cpp d3d12.lib dxgi.lib
.\target\ham18\ham_pipelines.exe --combined
.\target\ham18\ham_pipelines.exe --indirect
.\target\ham18\vodka.exe gpu-diagnostic
.\target\ham18\vodka.exe gpu-benchmark
python -B -m unittest scripts.tests.test_ham_window scripts.tests.test_ham_cpu scripts.tests.test_ham_indirect scripts.tests.test_ham_lite scripts.tests.test_ham_launcher scripts.tests.test_ham_metrics
~~~

Cargo check passou. A suíte Rust final aprovou 1.359 testes e ignorou 35
sem contar o subprocesso duplicado. Doze dos ignorados passaram na placa,
totalizando 1.371 aprovações distintas. Restaram 23, entre benchmarks
manuais, auditorias com dados externos, hardware específico e teste
exaustivo de ponto flutuante. Os oito testes de cache e doze de concorrência
passaram em 100 repetições cada. Um novo teste exige que uma consulta
existente conclua enquanto uma alocação diferente está bloqueada.

O teste sintético de FSR 3.1.6 a 640×368 para 1280×720, nitidez 0,1,
intervalo fornecido de 50 ms, teve 2.687 e 2.874 pixels RGB diferentes
do reset explícito nos dois quadros de controle após a interrupção. Com
a recuperação habilitada, zero diferenças nos dois quadros. O caso nativo
320×192 também passou. A placa criou 64 pipelines NoDXR de Combined,
seis de Sky e quatro de luz indireta. Esses testes não executam os passes
reais do jogo. Não afirmar ganho de FPS, redução de VRAM nem fim dos crashes.

O executável otimizado ham18 foi recompilado após o porte de cache.rs.
SHA-256 `C757DE96813CFAEE3809DA201099904709E588201529D4587A40DB1948F8D4C8`.
Diagnóstico D3D12, FSR e 300 passagens sintéticas a 720p concluídos.
O Cargo precisou copiar arquivos incrementais quando não pôde criar
hard links. O MSVC informou a criação de vodka.lib e vodka.exp.
Passaram 29 testes Python, inclusive atualização, abertura oculta com
--check e execução simulada dos 22 perfis. Conferidos os 113 arquivos
esperados por perfil, caminho salvo, quatro assinaturas de DLL, hashes das
cópias, configurações originais e BATs. Git diff --check passou.
O título não foi iniciado na validação das versões 1.7 e 1.8.

## Versão experimental 1.7 em 16/12/2026

Sem abrir o jogo a pedido do usuário. Motor ham17 compilado com
VODKA_BUILD_ID=HAM-Lite-1.7. Backup HAM-backup-v16-before-ham17.zip com
57 fontes verificados após reabrir o ZIP. A primeira verificação em modo
de escrita divergiu nos separadores de caminhos do Windows. SHA-256 do EXE
`831E264D36E3EA954D3459A36457AF3D8E71C1F5116A681F7795279F7AD9BB3A`.

- Opção 19, Cidade 1.7, deriva da 18. Opção 20 repete 19 com DRED completo.
  HAM_STRICT_LISTS=1 conserva as separações de listas sem exigir marcadores
  completos. Evita adiar o fechamento para reutilizar uma lista e dobrar
  barreiras entre listas. Pode aumentar o custo de CPU. Sem comprovação
  de efeito no erro 0x887A0006. Preservar a proteção RT e o layout v0.7.0.
- Da v0.7.3 (8ae22b0), host/sendprep.rs e copyback/buffers.rs evitam
  separar submissões quando há leituras de volta de texturas que impedem
  a divisão. O FSR volta a solicitar a limpeza do histórico após falha ou
  interrupção até o próximo despacho bem-sucedido. Mantida a conversão
  local de estados e a interface de geração de quadros da v0.7.0.
- De pager.rs, retenção padrão de 64 MiB em máquinas até 16 GiB,
  respeitando o valor explícito. Adaptação de heaps.rs usa RAM física
  disponível. Abaixo de 2 GiB para de reter páginas devolvidas e tenta
  liberá-las sem esperar pelo mutex, até 16 operações por varredura.
  Retoma a retenção a partir de 3 GiB. Pode haver mais recomissões.
  Esta mudança trata RAM do sistema. O orçamento de VRAM continua flexível.
- Os resumos locais registram o primeiro comando parcialmente concluído
  informado pelo DRED, presença de marcador, HRESULT, duração, intervalos
  com média >= 20 FPS e RAM disponível nos intervalos de apresentação
  com ao menos 2.000 desenhos por quadro. O filtro aproxima a parte jogável.
  Os dados de memória da placa têm cadência independente.

Cargo check do workspace com todos os alvos e build otimizado frozen
passaram. Cargo test --workspace --lib --bins --frozen aprovou 1.344
testes com 34 ignorados, excluído um subprocesso duplicado. Onze dos
ignorados passaram separadamente na GTX 1650, inclusive recuperação FSR
com imagens sintéticas, sincronização, cópias e detiling. Restaram 23.
Passaram 29 testes Python, os quatro pipelines, 16.640 amostras de cor,
diagnóstico e 300 passagens sintéticas a 720p. Conferidos hashes das
cópias e assinaturas das quatro DLLs. Os perfis 1 a 18 são idênticos
aos do backup. Sem medição da 1.7 em jogo.

## Versão experimental 1.6 em 16/12/2026

Motor ham15. Backups HAM-backup-v15-before-stability.zip e
HAM-backup-v16-marker.zip. Opção 16 deriva da 12 com retenção de arena
64 MiB, cache de descompressão 96 MiB, DRED hw e divisão e agrupamento
de envios desligados. Opções 17 e 18 derivam da 13, mesmos ajustes de
memória e política normal de envios. A 17 inclui marcadores completos,
a 18 usa DRED hw. Sete testes de janela passaram.

| Sessão da 16 | Intervalos | FPS por apresentações | Pausas >= 200 ms | Encerramento |
| --- | ---: | ---: | ---: | --- |
| 01h00min33 | 4 | 12,95 | 4 | GPU, Dispatch 120/191 |
| 01h04min02 | 7 | 10,93 | 3 | Janela fechada |
| 01h06min27 | 3 | 18,24 | 3 | GPU, Dispatch 118/189 |
| 01h08min20 | 13 | 11,57 | 3 | Janela fechada |

Nenhum dos 27 intervalos atingiu média de 20 FPS. Em 39 das 70 amostras
de RAM havia menos de 2 GiB disponíveis. Ambas as falhas registraram
0x887A0006 sem marcador do comando. Os registros não identificam a causa
ou o shader. A sessão das 05h52 na opção 17 ficou no menu, sem intervalos
elegíveis e com aviso de suspensão ao sair. Sem avaliação da opção 18.

## Versão experimental 1.5 em 16/12/2026

Meta de 20 FPS (50 ms por quadro). No HAM-VODKA-Lite.exe, usar Atualizar
e escolher manualmente 12. A seleção anterior permanece após a atualização.
Após carregar, aguardar 30 segundos. Olhar o piso e o corredor, alternar a
luz, sair e dirigir por dois minutos. Observar nitidez, cintilação, pausas
e objetos surgindo. Sem necessidade de gravar. Fechar normalmente.

- 12, Meta 20 FPS. Motor ham15, FSR 0,50, saída 720p, nitidez 0,1, viés
  adicional de mip zero, distância 30%, pedestres 50% e trânsito 65%.
  O teto de 20 FPS não acelera os quadros que já demoram mais de 50 ms.
- 13, Cidade leve. Mesmo teto, resolução e filtros. Distância 20%,
  pedestres 25% e trânsito 40%. Pode haver menos movimento nas ruas e
  objetos aparecendo mais perto da câmera. Os percentuais de população
  ajustam a geração ambiente, sem garantir uma contagem exata.
- 14, Controle do motor. Mesmo perfil da opção 1, inclusive teto de 30.
  Comparar 14 com 1 para isolar o novo motor. Os perfis 1 a 11 continuam
  em ham8. O BAT anterior permanece disponível.
- 15, Diagnóstico 20 FPS. Se houver falha da GPU na 12, repetir com 15
  para coletar DRED em ham15. Pode custar FPS. A opção 11 usa ham8.

O painel mostra a média de apresentações após o encerramento. O coletor
gera logs/*.summary.json ao terminar, preservando o código de saída.
O leitor associa cada linha de intervalos entre apresentações somente à
linha de FPS imediatamente seguinte. Soma o número de intervalos e divide
pelo tempo total das amostras pareadas com ao menos 2.000 desenhos por
quadro. O corte pode incluir carregamento. A mediana dos percentis 95 por
janela não é o percentil 95 da sessão. Comparar percursos semelhantes.
Na 1.1 opção 1 foram 14,23 FPS por esse cálculo (34 relatórios pareados).
Na 1.4 opção 11 foram 11,16 FPS (24 relatórios). São referências distintas.

### Código portado e limites

Base v0.7.0 e trechos locais de v0.7.3 (8ae22b0). Backups conferidos
HAM-backup-v14-before-engine.zip (53 arquivos) e HAM-backup-v14-barriers.zip.

- list/thin.rs e list/thin/trace.rs da v0.7.3 com registro adicional da
  prioridade máxima. Priorização das listas necessárias à submissão,
  escolha por trabalho restante, cache de até 48 listas por tipo.
- host.rs reaproveita blocos de constantes de 256 KiB e 1 MiB após a
  liberação das listas. Até 32 MiB ociosos nesse conjunto e até 64 MiB
  na reserva de scratch. Sem teto global de VRAM. Mantida a cópia com
  barreira UAV original. Sem mudanças de descritores ou da proteção RT.
- barriers.rs corrige conversão de layouts e máscaras de acesso e sincronia
  da fila compute. Prepara os estados antes de registrar o layout da textura
  no host. Preserva conversão para chamadas diretas e reexecução. Agrupa
  transições adjacentes compatíveis no mesmo lote. LARP_TRANSITION_RUNS=0
  desliga esse agrupamento. A configuração anterior tinha async compute
  desligado. Não há evidência de que esse erro tenha causado as quedas.
- Preservados os shaders ham11/combined e os ajustes de iluminação. Nenhuma
  alteração de saves, caches do jogo, driver ou tempo limite do Windows.

### Reprodução

~~~powershell
$env:VODKA_BUILD_ID = 'HAM-Lite-1.5'
cargo build --profile ham15 --frozen -p larp -j 4
cargo check --workspace --all-targets --frozen -j 3
cargo test --frozen -p larp-gpu -p larp-hle -p larp-game -p larp -p larp-shader -j 3 --lib --bins --no-fail-fast
python -B -m unittest scripts.tests.test_ham_window scripts.tests.test_ham_cpu scripts.tests.test_ham_indirect scripts.tests.test_ham_lite scripts.tests.test_ham_launcher scripts.tests.test_ham_metrics
~~~

Usar fsr e D3D12 da instalação ham8 validada em target/ham15, com as
licenças, depois de conferir assinaturas e hashes. O painel valida os
arquivos do motor selecionado. HAM_ENGINE aceita apenas ham8 e ham15.

### Validação local da 1.5

Build otimizado final com SHA-256
6B4ECAF4A6571ADDFC2DA945CC11C6105D028AA721383A686BBE6EE68029AE5A.
Verificação frozen do workspace em todos os alvos aprovada. O Cargo usou
cópias em vez de links físicos no cache incremental. O MSVC avisou sobre
a criação de vodka.lib e vodka.exp. Os primeiros testes de barreiras
detectaram a expectativa antiga de layout 27 para DIRECT_QUEUE_GENERIC_READ.
Corrigida para 25 conforme o SDK e a v0.7.3. Corrigidos avisos de conversão
sem uso preservando os caminhos de registro direto e de reexecução.

Na rodada final, CLI 50/1, jogo (larp-game) 79/0, GPU 591/21, HLE 280/2
e tradutor 172/7 (aprovados/ignorados). Cinco dos ignorados da GPU
passaram isolados com HAM_D3D12_DEBUG=0 e LARP_GPU_DETILE=1. Foram
reutilização de blocos após liberação, detiling CPU/GPU byte a byte,
diagnóstico da placa, duração de tabelas de descritores e leitura de
buffers. Total de 1.177 testes Rust distintos aprovados e 26 ignorados.
Os 47 testes de list::thin passaram com prioridades normal, demand e
above. Os 19 de barriers passaram também com LARP_TRANSITION_RUNS=0.

Passaram 26 testes Python, incluindo EXE --check, troca de perfil, resumo
e 15 processos simulados. Recarga simulada dos arquivos da 1.4 manteve
11 selecionado e permitiu selecionar 12. Onze perfis anteriores e ajustes
comuns idênticos ao backup. Arquivos de todos os perfis conferidos.
Quatro DLLs com assinaturas válidas e cópias com hashes iguais aos de ham8.
GTX 1650 aprovou quatro pipelines e 16.640 amostras dos filtros auxiliares.
O diagnóstico do motor final reconheceu D3D12, SM 6.6, Enhanced Barriers e
FSR local, com RT Tier 0. Benchmark sintético concluiu 300 passagens em
720p sem FSR ou RT. git diff --check passou. O jogo não foi aberto.
Nenhum resultado confirma ganho de FPS, economia de VRAM ou fim das quedas.

### Sessão da 1.5 opção 12 de 16/12 às 00h31min46s

Cinco intervalos elegíveis, mediana de 18,2 FPS e média de apresentações
de 15,37 FPS. A última amostra de 1.204 MiB antecede a parte jogável.
Perda do dispositivo 0x887A0006 às 00h35min46s sem DRED. Na gravação
de 18,77 s, a imagem congela perto de 8,6 s ao entrar na picape amarela,
com porta aberta e contador de FPS parado. A área de trabalho aparece
por volta de 16,7 s. Sem sincronização absoluta. A coincidência com a
entrada no veículo não identifica a causa. Comparar com 15 se repetir.

### Sessão da 1.5 opção 12 de 16/12 às 00h41min14s

Usuário fechou manualmente, sem observar crash. Vídeo de 179,27 s.
Entrou na picape e dirigiu. Quadro quase imóvel entre 21,0 e 24,2 s.
Compatível com a pausa de 3.192,8 ms terminando às 00h43min02s, RAM
disponível de 8 MiB às 00h43min01s, thin_wait_ms 3.165,8 e cinco pipelines
em criação. Esperas de PSO podem se sobrepor. Sem prova de paginação.
Outras pausas visíveis perto de 2min19s e 2min24s, com RAM disponível
de 573 a 794 MiB nas amostras próximas. Interior azul escuro, saída
saturada entre 2min30s e 2min36s. Última cena no píer.

Em 36 intervalos elegíveis, 13,29 FPS de apresentações, 13,05 FPS de
mediana, 76,6 ms. Última leitura de 4.323 MiB, pressão 4. Evento 153
nvlddmkm às 00h45min38s, perto do fim estimado do vídeo, seguido de
0x887A0006 às 00h45min49s. Sem DRED. Não há registro preciso do clique
de fechar. Não classificar como queda visível durante o percurso.
Próximo teste com 15. Não usar a entrada no veículo como gatilho certo.

## Versão experimental 1.4

Em 15/12 às 23h49min02s, a 1.3 opção 9 terminou com perda do dispositivo
DirectX 12, 0x887A0006 (DXGI_ERROR_DEVICE_HUNG). Evento 153 do nvlddmkm
às 23h48min55s. Mesmo erro na 1.2 opção 5 às 22h48min15s, sete segundos
após outro evento 153. Sem dados DRED em ambas. Causa raiz em aberto.

Perfil 11 (dred) repete 1 com LARP_D3D12_DRED=hw para solicitar progresso
das listas e dados de falhas de página da GPU. Pode custar desempenho.
Confirmar ativação no log ham-14-dred. Não alterar o tempo limite do Windows.
Backup HAM-backup-v13-before-dred.zip verificado. Dez perfis anteriores
preservados. Corrigida a expectativa de prefixo ham-13 no teste. Os quatro
testes do painel passaram, inclusive EXE --check e onze lançamentos simulados.
Artefatos validados. Sem teste real da opção 11 até aqui.

### Sessão da 1.4 opção 11 em 15/12 às 23h55

DRED confirmado ativo. Usuário não percebeu travamentos. Janela fechada
às 23h58min58s, aviso de suspensão incompleta um segundo depois, sem
perda do dispositivo. Sem falha para localizar pelo DRED. Em 24 intervalos
com pelo menos 2.000 desenhos por quadro, medianas de 10,6 FPS e 94,2 ms.
Última leitura de 4.510 MiB, pressão máxima 4. Maior pausa de 2.530,6 ms
às 23h56min42s, antes da primeira amostra de FPS elegível às 23h56min59s.
Após essa amostra, três pausas registradas de 200 ms ou mais com o mesmo
corte, máxima de 289,3 ms. Não atribuir estabilidade ou custo ao DRED
com apenas uma sessão. Manter 1 como referência sem diagnóstico.

### Segunda sessão da 1.3 opção 9 em 15/12 às 23h50

Em 23 intervalos com pelo menos 2.000 desenhos por quadro, medianas de
13 FPS e 77,1 ms. Última amostra de 4.514 MiB, pressão máxima 4. Das sete
pausas registradas de pelo menos 200 ms com esse corte, a maior ocorreu
às 23h52min59s. Dos 1.561 ms, 1.492 ms em gpu_wait_ms e 9,3 em thin_wait_ms.
Evento NVIDIA 153 às 23h53min59s e perda do dispositivo 0x887A0006 às
23h54min06s. Usuário informou fechamento. Ordem em relação ao comando
de fechar desconhecida. Terceiro registro desse padrão. Sem DRED.
Próximo teste com 11 da 1.4. Conferir a ativação antes de atribuir causa.

## Versão experimental 1.3

O usuário percebeu mais travadas e nenhuma melhora visual com a opção 7.
Manter 1 como referência. Em cinco sessões da 8 com intervalos de pelo
menos 2.000 desenhos por quadro, as medianas por sessão ficaram entre
11,6 e 12,4 FPS. Uma sexta sessão sem intervalos elegíveis ficou de fora.
Na 5, as três medianas foram 13,65, 12,6 e 16,3 FPS. Às 22h48min15s
de 15/12 a segunda registrou perda do dispositivo gráfico. A terceira
terminou sem essa mensagem. Cenas diferentes, sem causa determinada.

Atualizar preserva a seleção. Selecionar 9 manualmente e repetir o
corredor e o passeio por dois a três minutos após aquecimento.
9 repete 1 com LARP_THIN_TRACE_MS=100. A coleta pode afetar tempos.
10 repete 1 com LARP_MIP_BIAS=0 em vez de +0,5. Avaliar piso, fachada
e cintilação. Não restaura níveis descartados nem corrige a geometria.
As duas mantêm FSR 0,50, saída 720p, seis threads e proteção RT.

Usar python -B scripts/ham_metrics.py --min-draws 2000 com o log ham-13.
O corte vale para amostras de FPS e pausas registradas de pelo menos
200 ms. Pode incluir carregamento. --tail não corta pausas. O resumo
de submissões abrange o log inteiro. Comparar horários UTC dos eventos
antes de relacioná-los. As tarefas das outras threads podem se sobrepor.
Na sessão da 7 o máximo de 2.486 ms ocorreu antes do trecho analisado abaixo.

Backup HAM-backup-v12-before-trace.zip verificado. Oito perfis e ajustes
comuns idênticos ao backup. Dez perfis validados, hash do ham8 conferido,
22 testes Python aprovados sem ignorados, incluindo EXE --check e processos
simulados. Recarga simulada de 1.2 para 1.3 preservou 7 e permitiu escolher
9. Leitura dos dez logs da 1.2 e git diff --check passaram. Sem novo porte,
recompilação ou execução do jogo. Qualidade e desempenho aguardam teste.

### Sessão da 1.2, opção 7, em 15/12 às 19h00

FSR máximo 736×416, nitidez solicitada 0,1, perfil combined confirmado.
Entre 18h58min41s e 19h00min46s, 25 intervalos com ao menos 2.000
desenhos por quadro deram medianas de 11,8 FPS e 84,4 ms. A 1.1 opção 1
teve 13,65 FPS e 73,2 ms em 34 intervalos. Cenas e trajetos diferentes.
Nas 62 amostras de telemetria da 1.2, medianas de 73,53% de CPU do processo,
89,76% do sistema e 876,5 MiB de RAM disponível. Mínimo de 133 MiB às
18h59min09s. Última leitura de VRAM de 4.320 MiB às 18h59min49s, pressão
máxima 4. Sem recusas de compute ou descartes RT. Aviso de suspensão ao sair.

Às 19h00min30s houve uma pausa de 2.257,5 ms, dos quais 2.177,3 ms em
thin_wait_ms, sem espera explícita de GPU ou PSO nesse quadro. Amostra
de RAM disponível de 2.466 MiB naquele segundo. Investigar a tradução e
submissão de listas antes de atribuir o problema à RAM ou à escala FSR.
O contador de 0,9 FPS nesse intervalo diverge dos 29 quadros em 5,126 s
do relatório de apresentação. Não usar como FPS mínimo confirmado.
No vídeo de monitor a 848×478, contornos irregulares aos 15 s, piso
azulado e janela saturada aos 21 s. A compressão limita a comparação.

## Iniciador Windows com atualização local

Abrir HAM-VODKA-Lite.exe na raiz. O executável inicia o Python 3.12 local
com pythonw e mantém o terminal oculto. Preservar o BAT da 1.1. O caminho
privado permanece em .ham-game.local.txt. Os dados de telemetria e os
registros continuam em logs. Não versionar o executável.

Em cada nova versão, atualizar também scripts/ham_profiles.json com a
versão, opções e pastas de shaders após validar os artefatos. Manter os
identificadores dos modos equivalentes. Para trocar o motor ham8, ajustar
scripts/ham_cpu.py e os caminhos de validação e FSR em scripts/ham_panel.py.
O botão Atualizar relê esse painel e o manifesto local sem encerrar a
janela, preservando a seleção quando disponível. Uma sessão já iniciada
continua com os arquivos carregados. Preparar novos binários e shaders
em pastas separadas. O jogo precisa ser reiniciado para aplicar mudanças.
O botão não baixa arquivos, não opera o Git e não compila. Mudanças no
próprio host scripts/ham_launcher.py ou no bootstrap C# exigem reabertura.

~~~powershell
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /codepage:65001 /target:winexe /optimize+ /reference:System.Windows.Forms.dll /out:HAM-VODKA-Lite.exe scripts\HamLauncher.cs
python -B -m unittest scripts.tests.test_ham_window scripts.tests.test_ham_indirect scripts.tests.test_ham_cpu
~~~

Backup local HAM-backup-v11-before-launcher.zip com 47 arquivos conferidos.
O primeiro teste do EXE não encontrou a instalação de Python na pasta
redirecionada do ambiente. Corrigido com busca adicional no perfil local.
Dez testes passaram, incluindo verificação oculta do EXE com --check a
partir de outra pasta, seis modos com processo simulado, recarga de uma
versão de teste durante sessão simulada e preservação da tela anterior
com JSON inválido. O jogo não foi executado nos testes do iniciador.

## Versão experimental 1.2 em 15/12/2026

O usuário considerou aceitável a imagem da casa na 1.1 e gostou do
desempenho no passeio pela cidade. Relatou uma pequena travada ao alternar
a iluminação do corredor e pixelização durante toda a sessão. Não há
sincronização do interruptor com o log para atribuir a travada à luz.

No iniciador, Atualizar mantém a seleção anterior. Escolher explicitamente
7 (Imagem equilibrada, escala FSR 0,58) ou 8 (Imagem detalhada, 2/3).
Ambas usam nitidez FSR 0,1 em todas as cenas. Mantêm a saída 1280×720,
os shaders combinados, texturas, distância e seis threads da opção 1.
Tempos detalhados da GPU ficam desligados. Os seis perfis anteriores e
o BAT 1.1 foram preservados. O executável não requer recompilação.
Comparar com 1 em uma cena fixa e em movimento. Conferir na sessão
ham-12 a resolução interna reportada, serrilhado, cintilação e FPS.

Backup HAM-backup-v11-before-clarity.zip verificado. Testes locais
de atualização de seis para oito perfis preservaram a seleção. Dez
testes Python passaram, incluindo --check do iniciador e execução simulada.
O custo e a legibilidade em jogo dependem de medição.

## Versão experimental 1.1 em 15/12/2026

Usar `GTX1650-Lite-v11.bat` na raiz e começar com 1. Mantém o executável
ham8 verificado, FSR 0,50 a 720p, distância 30%, texturas dois níveis
abaixo, seis threads, detiling GPU elegível, curva SDR e proteção RT.
Backup local HAM-backup-v10-source.zip com 44 arquivos verificados.
Nenhuma mudança de saves ou caches. A v1.0 segue disponível.

1. Combined combina os dois ajustes abaixo.
2. Fill trata só a luz indireta difusa atual antes da mistura temporal.
   Usa luminância baixa como aproximação de sombra. Reduz o excesso de
   azul em relação ao verde e acrescenta luz neutra, com até 32% de
   aumento de luminância. Preserva preto e valores acima de 0,24 no
   domínio de exposição do shader. Não detecta paredes nem reconstrói
   DXR. Pode dessaturar uma luz azul intencional.
3. Glint reduz picos especulares em materiais ásperos quando a reprojeção
   tem peso alto. Limita o peso ao intervalo de zero a um. Evita três
   leituras de histórico quando o peso é zero. Pode atenuar brilhos reais.
4. Sky, controle idêntico à opção 5 da 1.0, sem os dois ajustes adicionais.
5. Memory repete 1 com LARP_LITE_PLACEMENT_PERCENT em 75 em vez de 80.
   Limita a colocação de cópias elegíveis segundo uso e orçamento, sem
   restringir todas as alocações. Pode elevar tráfego e uso de RAM. A
   última leitura da 1.0 opção 5 foi 673 MiB em Copies. Não presumir ganho.
6. Diagnostic repete 1 com LARP_CARD_TIMES=1. Pode reduzir os FPS.

Comparar a mesa e o piso antes e depois de acender a luz sem mover a
câmera. Repetir no controle 4 com horário semelhante se necessário.
Usar os registros ham-11-*.log e .cpu.csv. O relatório reconhece a
variante carregada em indirect_profile_loaded, as amostras de Copies e
a mediana da fila gráfica. Só soma os dois pares de vegetação nos
relatórios em que ambos aparecem. No diagnóstico válido antigo da 0.7
a mediana da soma foi 6,402 ms em 29 relatórios. O passe 34fb51b8a0312e82
teve 0,512 ms em 12 relatórios. Não extrapolar esses números para a 1.1.

O layout da v0.7.0 foi mantido. A v0.7.3 altera os descritores do passe
temporal e a contabilidade de placeline. Sem novo porte nesta revisão.
As três variantes partem de Sky e diferem dele somente no DXIL temporal.
O script sem --v11 reproduziu os 113 arquivos da 1.0 em pasta isolada.

### Reprodução e validação da 1.1

Com ham8 e Sky completos, usar o terminal x64 do VS 2022. Copiar D3D12
verificado e licenças de ham8 para target/ham11/D3D12 para o teste de PSO.

~~~powershell
python -I -B scripts/ham_temporal.py --v11
cl /nologo /std:c++17 /EHsc /Fo:target\ham11\ham_temporal.obj /Fe:target\ham11\ham_temporal.exe scripts\tests\ham_pipelines.cpp d3d12.lib dxgi.lib
.\target\ham11\ham_temporal.exe --indirect
cl /nologo /std:c++17 /EHsc /W4 /WX /Fo:target\ham11\ham_sky.obj /Fe:target\ham11\ham_sky.exe scripts\tests\ham_sky.cpp d3d11.lib d3dcompiler.lib
.\target\ham11\ham_sky.exe
python -B -m unittest scripts.tests.test_ham_indirect scripts.tests.test_ham_lite scripts.tests.test_ham_cpu scripts.tests.test_ham_launcher scripts.tests.test_ham_metrics
.\GTX1650-Lite-v11.bat --check
.\GTX1650-Lite-v11.bat --check-path *> $null
Get-ChildItem logs/ham-11-*.log | ForEach-Object { python -B scripts/ham_metrics.py --min-draws 2000 $_.FullName }
~~~

Passaram a verificação Cargo frozen em todos os alvos, 569 testes de
GPU com percentual 75 (20 ignorados), 17 testes Python, git diff --check,
as prévias dos seis modos, caminho salvo e diagnóstico. GTX 1650 criou os
quatro pipelines de teste. Os auxiliares D3D11 passaram em 16.640 amostras.
O benchmark concluiu 300 passagens. Esses testes não medem a interação
com o histórico real, os FPS ou a economia de memória do jogo.

### Sessão da 1.1 Combined em 15/12 às 18h46

O iniciador gerou log e CSV. Perfil combined carregado, FSR máximo
640×368, distância 30%, seis threads e passe SDR registrado. De 18h43min05s
a 18h46min01s, 34 intervalos com pelo menos 2.000 desenhos por quadro
deram medianas de 13,65 FPS e 73,2 ms. Em 88 amostras, medianas de CPU
de 81,05% no processo e 94,25% no sistema. RAM disponível mediana de
1.028 MiB e mínima de 581 MiB. Última amostra de VRAM de 4.162 MiB às
18h45min14s, Copies 705 MiB e pressão máxima 4. Sem recusas de compute
ou descartes RT registrados. Aviso de suspensão incompleta ao sair.

Nos dez últimos intervalos, 12,50 FPS contra 12,35 na 1.0 opção 5.
Sem ganho conclusivo. No vídeo aos 25–29 s a mesa segue azul e a parede
escura. Aos 30–36 s a luz local revela a madeira, com excesso de brilho
no corredor. A referência também muda ao acender a luz. Câmera e horário
diferem. O próximo teste de desempenho indicado é o perfil 6 para medir
os passes caros da 1.1, ausentes no relatório do modo 1.

### Diagnóstico da 1.1, opção 6, 15/12 às 18h48–18h52

Entre 18h49min38s e 18h52min10s, 29 intervalos com pelo menos 2.000
desenhos por quadro, 12 FPS e 83,4 ms de mediana. Foram associados 29
relatórios GPU a essas amostras por proximidade de horário (menos de
0,5 s). Mediana da fila gráfica de 80,72 ms, incluindo lacunas. O grupo
de desenhos com etapa final 3b8e20bfbc47af72 teve 4,41 ms de mediana
em 16 relatórios. Função visual não identificada. Os dois pares de
vegetação somaram 3,414 ms de mediana em 26 relatórios. Tempos de grupos
incluem outras etapas. Ausência nas listas de maior custo não indica zero.

Nas 75 amostras de telemetria do trecho, medianas de CPU de 79,96% no
processo e 94,75% no sistema, RAM disponível mediana de 1.028 MiB.
Última leitura de VRAM às 18h51min00s de 4.412 MiB, Copies 705 MiB,
pressão 4. Sem recusas de compute ou descartes RT registrados. Aviso
de suspensão incompleta ao sair.

Às 18h50min09s houve um intervalo de 1.847,9 ms com thin_wait_ms de
1.825,0 e gpu_wait_ms de 0. RAM disponível de 38 e 36 MiB nas amostras
adjacentes. O tempo em list/thin.rs inclui trabalho na própria thread
e esperas. Não demonstra sozinho paginação nem causa da pausa. Outro
intervalo de 1.874 ms ocorreu às 18h49min35s, antes da janela acima.
Se necessário, LARP_THIN_TRACE_MS separa etapas das submissões lentas.

## Versão experimental 1.0 Lite em 15/12/2026

Usar `GTX1650-Lite-v10.bat` e começar na opção 1. Backup local da 0.9
verificado em HAM-backup-v09-source.zip com 40 arquivos. Reutiliza o
executável ham8 validado, as DLLs locais, a telemetria CPU da 0.9 e a
proteção RT. Mantém detiling GPU elegível, seis threads, resolução de
saída 1280×720 e orçamentos de 3072/2048 MiB. Sem alteração dos saves.

1. Lite usa FSR 0,50, distância 30%, texturas dois níveis abaixo e
   filtro adicional de iluminação indireta.
2. Referência da 0.9 opção 2, FSR 0,58, distância 40%, texturas um nível
   abaixo. Mediana anterior de 13,1 FPS em 16 intervalos jogáveis.
3. Como 2 com FSR 0,50. Pode reduzir a nitidez e aumentar cintilação.
4. Como 3 com distância 30%. Reduz o alcance de detalhe de objetos e
   grama e antecipa o descarte de objetos pequenos. Pode causar aparições
   bruscas. Não reativar os shaders de vegetação retirados nas duas bases.
5. Como 4 com texturas dois níveis abaixo desde a inicialização. Em
   pressão 4 a redução adaptativa já chega a dois. Não presumir economia.
6. Como 1 com tempos detalhados de GPU, com possível custo de coleta.

Comparar 1 com 5 para isolar o novo filtro. O shader 34fb51b8a0312e82
aplica ham_filter_sky à luz difusa e especular primária atual antes da
mistura temporal. Usa o componente Z da normal e força máxima do parâmetro
de abrigo. Não classifica interiores. Pode dessaturar luz azul legítima.
Não refiltra diretamente o histórico. A versão de upstream 8ae22b0 altera
os descritores desse shader. Preservado o layout da base sem novo porte.
Os conjuntos Sky e temporal diferem em um DXIL entre 113 arquivos.
O modo padrão reproduziu o DXIL anterior byte a byte. Mantidas 45 chamadas
contadas de leitura, amostragem, coleta e gravação de textura.

Com a instalação da 0.9 pronta, usar o terminal de desenvolvimento x64
do VS 2022. Para o teste de pipelines, copiar também D3D12 validado com
as licenças para target/ham10/D3D12.

~~~powershell
python -I -B scripts/ham_temporal.py
cl /nologo /std:c++17 /EHsc /Fo:target\ham10\ham_temporal.obj /Fe:target\ham10\ham_temporal.exe scripts\tests\ham_pipelines.cpp d3d12.lib dxgi.lib
.\target\ham10\ham_temporal.exe --temporal
python -B -m unittest scripts.tests.test_ham_lite scripts.tests.test_ham_cpu scripts.tests.test_ham_launcher scripts.tests.test_ham_metrics
.\GTX1650-Lite-v10.bat --check
.\GTX1650-Lite-v10.bat --check-path *> $null
Get-ChildItem logs/ham-10-*.log | ForEach-Object { python -B scripts/ham_metrics.py --min-draws 2000 $_.FullName }
~~~

Cargo check frozen passou em todos os alvos. GPU com 569 testes aprovados
e 20 ignorados. Passaram 14 testes Python, git diff --check, BAT, caminho
salvo, diagnóstico, criação de ambos os pipelines na GTX 1650, 8.448
amostras dos auxiliares isolados de cor e SDR e 300 passagens sintéticas.
Os testes não executam o passe temporal completo no jogo. Verificar
temporal_blue_loaded, fsr_max_render, initial_draw_scale_pct e a gravação
da cena. Carregamento do shader não garante despacho. Aguardar a medição
de FPS, uso de memória e qualidade visual.

### Sessão da 1.0 Lite em 15/12 às 18h20

Opção 1 confirmada, FSR máximo 640×368, distância 30%, shader temporal
carregado, passe SDR registrado. Sem recusas de compute ou descartes RT
registrados. Ao sair houve aviso de suspensão incompleta. Entre 18h16min24s
e 18h20min16s, 45 intervalos com pelo menos 2.000 desenhos por quadro
deram medianas de 13,6 FPS e 73,4 ms. Nas 115 amostras de CPU e memória,
medianas de 81,55% do processo, 95,95% no sistema e 1.072 MiB de RAM
disponível. Mínimo de 221 MiB às 18h16min32s. Última leitura de VRAM
de 4.327 MiB, pressão máxima 4.

Nos dez últimos intervalos, 12,6 FPS contra 12,55 na 0.9 opção 2, com
7.045,5 contra 8.102,5 desenhos por quadro. As durações e cenas diferem.
Sem ganho sustentado demonstrado. Piso violeta granulado e pontos claros
entre 22 e 33 s. O horário do cenário mudou. Comparar com opção 5 da
1.0 na mesma luz e posição para avaliar o filtro antes de atribuir a causa.

### Sessão da 1.0 Texturas em 15/12 às 18h27

Opção 5 sem o novo filtro temporal, FSR máximo 640×368 e distância 30%.
De 18h24min11s a 18h27min34s, 40 intervalos elegíveis deram medianas
de 13,3 FPS e 75 ms. Nas 100 amostras de CPU e RAM, medianas de 79,05%
do processo, 94,03% do sistema e 1.537,5 MiB disponíveis, mínimo 676 MiB.
Última leitura de VRAM de 4.233 MiB, pressão máxima 4. Sem recusas de
compute ou descartes RT registrados. Aviso de suspensão incompleta ao sair.
Nos últimos 12 intervalos, 12,65 FPS contra 12,55 na opção 1.

No vídeo de 59 s, a mesa está azul aos 22 s. A iluminação local muda
entre 22 e 24 s e o piso ganha tom de madeira. Persistem tons violeta
perto da porta. Não atribuir a mudança ao filtro, que ficou desligado
durante toda a sessão. Usar a opção 5 como controle para investigar a
contribuição da luz ambiente em sombra. Aos 57 s o painel indica GPU
a 100% e 12 FPS. Uma leitura instantânea não representa toda a sessão.

## Versão experimental 0.9 CPU Assist em 15/12/2026

Abrir `GTX1650-Lite-v09.bat` pela raiz. Mantém o executável otimizado
ham8 e os shaders Sky da opção 1 da 0.8, FSR 0,58, distância 40%, curva
SDR e proteção RT. Não houve recompilação do executável ou mudança de
iluminação. Backup local verificado em HAM-backup-v08-source.zip (37
arquivos). Não publicar. Python 3.12 local, apenas biblioteca padrão.

1. CPU6 usa LARP_GPU_DETILE=0 para reorganizar na CPU os níveis de
   textura que iriam ao caminho GPU de mips.rs. Seis threads de gravação.
2. Referência com detiling na GPU quando elegível e seis threads.
3. GPU8 repete 2 com oito threads.
4. CPU8 repete 1 com oito threads.
5. Budget repete 2 com orçamento de placa de 2816 MiB em vez de 3072.
6. RAM70 repete 5 com LARP_LITE_PLACEMENT_PERCENT em 70 em vez de 80.
   Pode deslocar cópias para RAM e elevar o tráfego pelo barramento.

As opções de detiling e o limite de oito threads foram conferidos também
na v0.7.3. Dez excedem o limite dessa base. Não houve novo porte nesta
rodada. As threads gravam comandos, sem transferir os shaders de iluminação
para o processador. A transferência de trabalho pode aumentar engasgos.

Comparar primeiro 1 e 2 com o mesmo percurso após aquecimento. Ler
logs/ham-09-*.log com ham_metrics.py --min-draws 2000 e o arquivo
correspondente .cpu.csv com python -I -B scripts/ham_cpu.py --report
seguido do caminho. Coleta a cada 2 s em UTC. process_pct é a fração
da capacidade de CPU total usada pelo processo. logical_N_pct inclui
todos os processos do Windows. available_mib mede RAM física livre/disponível.
Cruzar os horários com o trecho jogável. O resumo do CSV inclui menus.

Validação local da 0.9 com o jogo fechado

- O primeiro teste com PDH não retornou contadores individuais. A leitura
  por SystemProcessorPerformanceInformation retornou os 12 processadores
  lógicos. Carga sintética de uma thread registrou 8,33% do total.
- BAT --check e --check-path passaram. Onze testes Python aprovados
  incluindo prévias dos seis perfis e processo simulado. Reproduzir com
  python -B -m unittest scripts.tests.test_ham_cpu scripts.tests.test_ham_launcher scripts.tests.test_ham_metrics
- Cargo frozen com LARP_GPU_DETILE=0 e limite de colocação 70 teve
  569 testes GPU aprovados e 20 ignorados. Um dos ignorados passou
  separadamente com detiling GPU ligado e HAM_D3D12_DEBUG=0, comparando
  CPU e GPU byte a byte. Três testes subrender passaram. Restaram 19
  ignorados na suíte GPU. git diff --check passou. FPS e comportamento
  no jogo aguardam teste. Manter o BAT da versão anterior disponível.

### Sessão CPU6 da 0.9 em 15/12 às 18h02

Opção 1, seis threads confirmadas. Com o corte de 2.000 desenhos por
quadro, 23 intervalos renderam medianas de 12,4 FPS e 80,6 ms. Entre
18h00min10s e 18h02min05s, 57 amostras de telemetria deram medianas de
81,4% para o processo e 95,5% para o sistema (média dos 12 processadores
lógicos por amostra). RAM disponível mínima de 711 MiB, mediana de 1.280 MiB.
Nos últimos 12 intervalos houve 12,2 FPS e uso total mediano de 86,0%.
Última leitura de VRAM de 4.205 MiB às 18h01min04s, pressão máxima 4.
Sem recusas de compute ou descartes RT registrados. Aviso de suspensão
incompleta ao sair. Persistem o piso azul aos 32 s e o contraste excessivo
na saída aos 42 s. A diferença de 0,1 FPS para a 0.8 Sky é inconclusiva.
Comparar com a opção 2 na mesma cena antes de aumentar as threads.

### Sessão de referência da 0.9 em 15/12 às 18h06

Opção 2 com seis threads e detiling GPU habilitado. Nos 16 intervalos
com pelo menos 2.000 desenhos por quadro, medianas de 13,1 FPS e 76,65 ms.
Entre 18h05min21s e 18h06min39s, 38 amostras deram medianas de 80,7% de
CPU do processo e 93,3% no sistema. RAM disponível mínima de 672 MiB,
mediana de 1.531 MiB. Última leitura de VRAM de 4.145 MiB às 18h06min18s,
pressão máxima 4. Sem recusas de compute ou descartes RT registrados.
Repetiu o aviso de suspensão incompleta ao sair.

Nos dez últimos intervalos elegíveis, opção 1 com 12,2 FPS e opção 2
com 12,55. Os percursos e durações diferem. Sem vantagem demonstrada
para detiling na CPU. Manter opção 2 como referência. No vídeo aos 50 s
o painel indicou 12 FPS e GPU a 100% naquele instante. Piso azul e
janelas saturadas persistem. Avaliar custo da resolução antes de aumentar
threads. A opção 3 da 0.8 usa FSR 0,50 com os mesmos shaders Sky.

## Versão experimental 0.8 Sky em 15/12/2026

Abrir `GTX1650-Lite-v08.bat` pela raiz e escolher 1. O BAT lê o caminho
local já salvo. Manter a 0.7 disponível para comparação. O backup local
`HAM-backup-v07.zip` contém 28 arquivos e foi conferido antes da edição.
O caminho privado do título fica fora do arquivo.

Na última sessão válida da 0.7 em Lean, 22 intervalos com pelo menos
2.000 desenhos por quadro tiveram medianas de 11,8 FPS, 84,7 ms e 8.827
desenhos. A última amostra foi 4.372 MiB com pressão máxima 4. Não houve
recusas de compute nem descartes por estruturas ausentes registrados.
O vídeo ainda mostrava azul no piso, janelas estouradas e interior escuro
mesmo sem reflexos das sondas. O registro de diagnóstico válido apontou
dois pares de shaders de vegetação entre os mais caros. Os dois registros
confirmaram escala de distância de 50%. Desconsiderar a sessão interrompida.

- Portado de v0.7.3 (`8ae22b0`) o trecho de `heaps.rs` que varre as
  reservas Card e CardTilesFixed. Com orçamento válido ultrapassado, uma
  reserva inteiramente vazia pode sair após 1 s. Em placa de orçamento
  apertado a partir do alvo e até o orçamento, aguarda 5 s. A reserva
  permanece quando o grupo não pode crescer. Não há teto de VRAM garantido.
- O iniciador reduz a distância de detalhes dos objetos e da grama e
  antecipa o descarte de objetos pequenos pela opção existente de escala.
  Configurações individuais explícitas têm prioridade. Pode surgir
  vegetação de repente. Os shaders de vegetação aposentados continuam fora.
- Os dois FinalGather partem do modo Lean da 0.7. O filtro experimental
  reduz a saturação da luz azul do céu conforme a normal e a oclusão
  ambiente, preservando a luminância desse termo antes da cor do material.
  Não detecta paredes. A exposição automática do FSR permanece igual.
- HAM_SDR_CURVE=1 seleciona uma curva de brilho antes da interface no
  lugar do ajuste anterior. O maior canal controla o ganho comum. Preto
  fica em zero e branco puro vai para 0,95. Não recupera detalhes já
  saturados. Só atua na apresentação SDR elegível com plano de interface
  separado. O registro `HAM SDR scene correction recorded` confirma a
  primeira gravação do passe, sem garantir que todos os quadros o usem.
- A opção 1 usa filtro, FSR 0,58 e distância 40%. A 2 desliga só o filtro.
  A 3 troca apenas o FSR para 0,50 em relação à 1. A 4 remove apenas o
  termo difuso do céu desses dois passes para diagnóstico. A 5 adiciona
  tempos detalhados à 1. A 6 repete a 1 com distância de 50%. A 7 usa
  o ajuste SDR antigo de 0,025 no lugar da curva, mantendo o resto da 1.
- Repetir com câmera e horário semelhantes por dois minutos após aquecer,
  olhando piso, janela, saída da casa e fachada. Comparar 1 com 2 para
  cor, 1 com 6 para distância, 1 com 7 para contraste e 1 com 3 para
  resolução. Conferir no log
  a escala aplicada. O corte de 2.000 desenhos é uma aproximação para
  excluir menus. Ele só afeta as amostras de quadros. Os relatórios de
  GPU e memória têm cadências independentes.

### Reprodução da 0.8

Usar o PowerShell de desenvolvimento x64 do VS 2022 na raiz. Manter
`target/ham6/ham-no-dxr` completo e copiar para `target/ham8` os diretórios
D3D12 e fsr de ham6 com licenças, validando assinaturas e hashes.

~~~powershell
$env:VODKA_BUILD_ID = 'HAM-Lite-0.8-Sky'
cargo build --profile ham8 --frozen -p larp -j 4
python -B scripts/ham_probes.py --v08
cl /nologo /std:c++17 /EHsc /Fo:target\ham8\ham_probes.obj /Fe:target\ham8\ham_probes.exe scripts\tests\ham_pipelines.cpp d3d12.lib dxgi.lib
.\target\ham8\ham_probes.exe --sky
cl /nologo /std:c++17 /EHsc /W4 /WX /Fo:target\ham8\ham_sky.obj /Fe:target\ham8\ham_sky.exe scripts\tests\ham_sky.cpp d3d11.lib d3dcompiler.lib
.\target\ham8\ham_sky.exe
python -B -m unittest scripts.tests.test_ham_launcher scripts.tests.test_ham_metrics
.\GTX1650-Lite-v08.bat --check
.\GTX1650-Lite-v08.bat --check-path *> $null
Get-ChildItem logs/ham-08-*.log | ForEach-Object { python -B scripts/ham_metrics.py --min-draws 2000 $_.FullName }
~~~

### Validação da 0.8

- Build ham8 otimizado e git diff --check passaram. O MSVC avisou da
  criação de vodka.lib e vodka.exp. O SHA-256 final do executável é
  `9874AD4319D8AA6F0E6AF45680A85644652BAEB48712B38598AF90F382C68469`.
  O BAT passou nas verificações de instalação e caminho salvo. O diagnóstico
  identificou o FSR local. O benchmark concluiu 300 passagens sintéticas a
  720p sem FSR ou RT. Não usar esse resultado para estimar FPS do título.
- Cargo check passou em todos os alvos do workspace. GPU 569 aprovados
  e 20 ignorados, tradutor 172 e 7, CLI 50 e 1. Diagnóstico e detiling
  foram executados separadamente com HAM_D3D12_DEBUG=0 e passaram.
  Total de 793 aprovações distintas e 26 ignorados. Oito testes Python
  passaram incluindo os sete modos do BAT e rejeição de caminho inválido.
- A GTX 1650 criou os seis pipelines D3D12 da 0.8, quatro da 0.7 e 64
  variantes NoDXR da 0.6. O controle é idêntico nos 113 arquivos à 0.7
  Lean. Nos outros dois conjuntos só mudam os dois DXIL de FinalGather.
  O teste de criação de pipelines não executa os passes do título.
- O teste D3D11 na GTX 1650 passou em 8.448 amostras. Para a cor do céu
  alterou as 560 previstas em 4.096, com erro absoluto de luminância abaixo
  de 0,00001. A curva SDR preservou as proporções de 4.096 cores e a
  ordem de 256 níveis de cinza. FXC compilou corner e texel em Shader
  Model 5.1 com avisos como erros.

### Sessão da 0.8 Sky, opção 1, em 15/12 às 17h42

Com pelo menos 2.000 desenhos por quadro, a 0.8 teve 25 intervalos e
medianas de 12,3 FPS, 81,2 ms e 8.609 desenhos. A 0.7 Balanced das 17h34
teve 39 intervalos, 11,0 FPS, 91,0 ms e 8.991 desenhos. Últimas leituras
de 4.146 e 4.338 MiB, respectivamente, com pressão máxima 4 em ambas.
As cenas e durações variam. Não atribuir a diferença a uma única mudança.
Ambas sem recusas de compute ou descartes por estruturas ausentes no log.

A 0.8 registrou o passe SDR e distância 40%. O vídeo ainda mostra piso
azul granulado aos 16 s e personagem em silhueta diante da porta aos 22 s.
Ao sair, o log indicou suspensão incompleta no prazo.

### Sessão da 0.8 NoSky, opção 4, em 15/12 às 17h51

Os dois FinalGather NoSky foram carregados. O piso azul granulado persiste
aos 32 s, e o contraste entre o interior e a porta continua excessivo aos
37 s. Retirar o termo difuso do céu nesses passes foi insuficiente. A luz
externa e o percurso diferem entre vídeos. Manter a opção 1 como referência.

Com pelo menos 2.000 desenhos por quadro, NoSky teve 82 intervalos,
medianas de 14 FPS e 71,5 ms. Nos 12 últimos intervalos elegíveis de cada
sessão, a opção 1 teve 12,05 FPS e 83,05 ms e a 4 teve 11,55 FPS e 86,6 ms.
Esses recortes não sincronizam cenas. Sem ganho confirmado. Última amostra
NoSky de 4.209 MiB, pressão máxima 4. Sem recusas de compute ou descartes
por estruturas ausentes registrados. Repetiu o aviso de suspensão ao sair.

## Versão experimental 0.7 Lite

Usar o GTX1650-Lite-v07.bat. O executável continua sendo o ham6 validado
abaixo, por isso o identificador interno mostra 0.6. A primeira linha do
log e os diretórios de shaders distinguem os modos da 0.7. O caminho do
título permanece em .ham-game.local.txt, ignorado pelo Git.

O log Balanced completo da 0.6 terminou com 9,95 FPS e 100,4 ms de mediana
nos últimos dez intervalos, última leitura de 4195 MiB e pressão 4. Não
houve recusas de compute nem descartes por estruturas ausentes no registro.
O vídeo ainda mostrou ambiente interno escuro e reflexos azuis no piso.

1. Equilibrado usa FSR 0,58 e uma amostra do atlas por lóbulo especular.
   Reduz o excesso do canal azul das sondas conforme a rugosidade. A escolha
   do mip mais próximo pode produzir transições visíveis.
2. Comparação mantém FSR 0,58 e zera só as saídas especulares das sondas
   nos dois FinalGather. Preserva iluminação difusa e metadados de profundidade.
3. Desempenho usa os shaders do modo 2 e FSR 0,50.
4. Diagnóstico usa o modo 1 com LARP_CARD_TIMES=1. A coleta pode custar FPS.

Os quatro modos pedem HAM_SHADOW_LIFT=0.025 para suavizar sombras na
apresentação SDR elegível. Pode clarear o preto. Comparar 1 e 2 no mesmo
piso para investigar o azul e 2 e 3 para medir o efeito da escala. Usar
4 por dois minutos para localizar gargalos. Os tempos de GPU registram
somente os itens mais caros de cada intervalo. Ausência não significa zero.

### Reprodução e validação de 14/12/2026

Com a 0.6 pronta, no PowerShell de desenvolvimento x64 do VS 2022:

~~~powershell
python -B scripts/ham_probes.py
cl /nologo /std:c++17 /EHsc /Fo:target\ham7\ham_probes.obj /Fe:target\ham6\ham_probes.exe scripts\tests\ham_pipelines.cpp d3d12.lib dxgi.lib
.\target\ham6\ham_probes.exe --probes
.\GTX1650-Lite-v07.bat --check
.\GTX1650-Lite-v07.bat --check-path
python -B -m unittest scripts.tests.test_ham_metrics
Get-ChildItem logs/ham-07-*.log | ForEach-Object { python -B scripts/ham_metrics.py --tail 10 $_.FullName }
~~~

- Apenas os dois FinalGather diferem dos 108 DXIL da 0.6 em cada conjunto.
  A compilação padrão reproduziu ambos byte a byte. As instruções SampleLevel
  por shader passaram de 5 para 4 e 3. Isso não mede tempo de execução.
- A GTX 1650 criou os quatro pipelines de teste. Diagnóstico D3D12/FSR,
  quatro prévias do BAT, caminho local e dois testes do leitor passaram.
- Cargo check em todos os alvos passou. GPU teve 567 testes aprovados e
  20 ignorados. Tradutor teve 172 aprovados e 7 ignorados. Nenhuma falha.
- Ainda sem medição da 0.7 no jogo. Não atribuir o azul às sondas sem
  comparar os modos. A v0.7.3 usa outros bindings e não foi incorporada
  nesta revisão. Manter o BAT e os binários da 0.6 para retorno.

## Versão experimental 0.6 NoDXR

Usar `GTX1650-Lite-v06.bat` e começar com a opção 1, Balanced. O perfil
ham6 é separado do ham. Os executáveis compartilham os dados normais do
título. Usar o BAT para selecionar a pasta de shaders correta. A opção 2
muda apenas a escala do FSR. Para comparar, o BAT da 0.5 continua disponível.

O registro Balanced da 0.5 mostrou 64 recusas de shaders de computação
seguidas de nova tentativa, sete recusas finais e cinco identificadores
com despachos descartados por falta de estruturas. A mediana dos dez
últimos intervalos ficou em 14 FPS. A pressão alcançou 4. O vídeo apresentou
imagem branca e iluminação magenta. A relação causal ainda precisa ser testada.

`scripts/ham_no_dxr.py` gera variantes em `target/ham6/ham-no-dxr` sem
editar o HLSL original. Substitui consultas por raios sem interseção,
preservando as demais operações. Os passes 0873f80dd84a3c5c e 51ada146938b49a2
só gravam quando há interseção, portanto são vazios nesse modo. Os outros
62 mantêm gravações. Esses shaders não simulam geometria nem oclusão.
Pode haver perda de sombras, reflexos e contraste. Não desligar
`LARP_DROP_UNBUILT_RT`. A remoção de raízes reservadas sem uso se restringe
à pasta experimental e considera os registros ativos do DXIL.

### Reprodução local

Na raiz, usar o PowerShell de desenvolvimento x64 do VS 2022. A pasta
`target/ham6` precisa das cópias validadas de D3D12 e fsr com licenças.
Terminar a geração antes de testar ou abrir o jogo.

```powershell
$env:VODKA_BUILD_ID = 'HAM-Lite-0.6-NoDXR'
cargo build --profile ham6 --frozen -p larp -j 4
python -B scripts/ham_no_dxr.py
cl /nologo /std:c++17 /EHsc /Fo:target\ham6\ham_compare.obj /Fe:target\ham6\ham_compare.exe scripts\tests\ham_pipelines.cpp d3d12.lib dxgi.lib
.\target\ham6\ham_compare.exe --baseline
.\target\ham6\ham_compare.exe
.\GTX1650-Lite-v06.bat --check
Get-ChildItem logs/ham-06-*.log | ForEach-Object { python -B scripts/ham_metrics.py --tail 10 $_.FullName }
```

### Resultados da 0.6 em 14/12/2026

- Build otimizado ham6, verificação do BAT, diagnóstico D3D12/FSR e 300
  passagens sintéticas concluídos. Ambas as opções rejeitaram caminho inválido.
  SHA-256 do executável `5F5DDABEA8E4380E281E3C9EC2B87A879A5F9F4598F8D0526C52F67FD93883BC`.
- Cargo check em todos os alvos do workspace passou. GPU teve 567 testes
  aprovados e 20 ignorados. Tradutor teve 172 aprovados e 7 ignorados.
- Foram preparados 108 DXIL, incluindo 64 variantes sem consultas DXR.
  Na GTX 1650, a verificação independente de criação de pipelines recusou
  64 de 64 originais (retorno não zero esperado na opção --baseline) e
  aceitou as 64 variantes. O teste usa assinaturas de raiz de laboratório
  compatíveis com os recursos de cada conjunto. Não despacha o trabalho
  nem valida as imagens do título.
- O próximo teste deve repetir a saída da casa e a visão da fachada.
  Comparar os campos compute_retries, compute_refused e rt_drops, além
  dos FPS, tempo por quadro e VRAM. O número de shaders carregados não
  indica quantos despachos foram executados.

## Versão experimental 0.5 GI1

Branch `codex/gtx1650-lite`. A comparação com v0.7.3 (`8ae22b0`) abrange
84 commits e 416 arquivos alterados. Integração seletiva sobre v0.7.0.

- `cardmem.rs` adapta o controle de pressão da v0.7.3. Dentro da margem
  mantém o nível 2. Acima de um orçamento válido permite alcançar 4, um
  nível a cada 8 quadros sob pressão. Recuperação gradual após pelo menos
  450 quadros tranquilos. Pode reduzir o detalhe próximo. O percentual
  configurável de 40 a 80 limita a colocação de cópias, com padrão 80.
  Os orçamentos de inicialização não garantem um teto de VRAM total.
- `subrender.rs` e `placement.rs` trazem a seleção de threads da v0.7.3
  (6 com 12 processadores lógicos). Respeitar `LARP_SUBRENDER_WORKERS`.
  O tradutor incorpora a simplificação de desvios de `7e28100` e o teste
  de `8e08d4f`. A motivação original foi um problema em placas Radeon.
- Os shaders `2dc364df5d3278b8` e `940c2635dc1312f4` mantêm os bindings
  da base. Validam sondas antes das leituras, protegem a normalização,
  a oclusão e a raiz quadrada, e evitam propagar irradiância difusa não
  finita. Sem sonda, preservam a contribuição ambiente e zeram as saídas
  dependentes dessa sonda. Isso não implementa ray tracing por software.
- Shadow Lift continua opcional (`HAM_SHADOW_LIFT=0` no BAT). Somente a
  apresentação SDR elegível solicita o efeito antes da interface.

## Compilar e validar

Executar no PowerShell na raiz do projeto. O perfil ham herda release.

```powershell
$env:VODKA_BUILD_ID = 'HAM-Lite-0.5-GI1'
cargo check --workspace --all-targets --frozen
cargo test --frozen -p larp-gpu -p larp-shader --lib --no-fail-fast
cargo test --frozen -p larp --bin vodka subrender::tests
$env:HAM_D3D12_DEBUG = '0'
cargo test --frozen -p larp-gpu --lib -- --ignored ham_gtx1650_diagnostic gpu_matches_cpu_detile_byte_for_byte --test-threads=1 --nocapture
Remove-Item Env:HAM_D3D12_DEBUG
cargo build --profile ham --frozen -p larp -j 3
.\GTX1650-Lite-v05.bat --check
.\target\ham\vodka.exe gpu-diagnostic
```

O build prepara `target/ham/shader-replace`. Após uma limpeza, restaurar
as pastas D3D12 e fsr com as DLLs assinadas e licenças da instalação
validada. O BAT anterior continua apontando para `target/release`.

## Comparação no jogo

Usar `GTX1650-Lite-v05.bat` com a cópia autorizada. Modo 1 usa FSR Balanced
(0,58), modo 2 usa Performance (0,50). Ambos usam Series S, 1280×720,
30 FPS de limite, 3072 MiB de orçamento de placa e 2048 MiB de streaming.
Repetir a mesma cena, câmera e horário após o aquecimento por pelo menos
dois minutos em cada modo. Conferir cantos escuros, janelas, pele, reflexos
e textura próxima. Guardar os logs em `logs/ham-05-*.log`.

```powershell
python -B scripts/ham_metrics.py --tail 10 diagnostico_gpu.txt
Get-ChildItem logs/ham-05-*.log | ForEach-Object { python -B scripts/ham_metrics.py --tail 10 $_.FullName }
```

O relatório calcula a mediana dos últimos dez intervalos de FPS e tempo
por quadro. Memória e pressão usam todas as amostras disponíveis. O log
antigo apresentou 12,5 FPS, 79,95 ms, 8 threads, pressão máxima observada
2 e última amostra de 4565 MiB. Não comparar menus com cenas jogáveis.

## Validação local em 14/12/2026

- `cargo check --workspace --all-targets --frozen`, build otimizado ham,
  `git diff --check` e BAT com `--check` passaram. O linker MSVC informou
  a criação de vodka.lib e vodka.exp como aviso. O executável final
  HAM-Lite-0.5-GI1 tem SHA-256
  `CFDE811FB9219D4AD7A841467FCB9A937AD6B2BAA0DC90D33749B677DCB4FA54`.
- Ambos os modos recusaram um caminho inexistente. O diagnóstico do
  executável final reconheceu FidelityFX/FSR e o benchmark completou 300
  passagens. As 566 verificações da GPU passaram também nas repetições
  com LARP_LITE_PLACEMENT_PERCENT em 60 e 80. Contando cada teste só uma
  vez, 790 passaram e 26 ficaram ignorados nas três suítes abaixo.
- DXC cs_6_6 com avisos como erros passou nos dois shaders. Os hashes
  SHA-256 conferem com os DXIL de ham e diferem dos de release.
- FXC vs_5_1 e ps_5_1 compilou as duas entradas da composição SDR/HDR.
- Verificadas assinaturas e cópias locais de D3D12Core e das três DLLs FSR.
- Testes de biblioteca de GPU (566 aprovados, 20 ignorados), tradutor
  (172 aprovados, 7 ignorados) e CLI (50 aprovados, 1 ignorado). Os três
  testes de subrender estão incluídos nos 50 da CLI.
- Dos ignorados, dois foram executados explicitamente na GTX 1650.
  Com a camada de depuração ligada, a criação do dispositivo falhou
  com 0x80070057. Em processo novo, com HAM_D3D12_DEBUG=0, o diagnóstico
  e a comparação byte a byte de detiling na GPU e CPU passaram.
  Essa opção só se aplica ao teste. A causa da falha da camada permanece aberta.
- O diagnóstico reportou 3935 MiB, SM 6.6, Enhanced Barriers, mesh shaders,
  Resource Binding Tier 3, ondas de 32 e DXR Tier 0. O teste sintético
  desenha 300 passagens a 720p sem FSR ou RT e não estima os FPS do jogo.
- O leitor de métricas foi verificado com o histórico, um log vazio e
  uma mudança para nível 4. O registro de cada sessão é local.
- A medição de FPS e a confirmação visual no jogo dependem do teste do usuário.
