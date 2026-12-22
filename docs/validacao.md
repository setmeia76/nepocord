# Antes de publicar

## Testar o pacote

1. No GitHub, abra **Actions → Nepocord Windows x64**. Confira se o commit é o que pretende distribuir. O workflow roda ao enviar a branch de desenvolvimento ou uma tag de versão. O disparo manual fica disponível quando o workflow existir na branch padrão.
2. Verifique o resultado dos testes e da instalação silenciosa. Baixe o artefato. O instalador e seu arquivo de hashes devem vir da mesma compilação.
3. Em um Windows x64 limpo, compare o SHA-256 e confirme a instalação sem administrador. Abra pelo menu Iniciar, redimensione a janela, verifique a escala da fonte e a bandeja. Confirme o comportamento do WebView2 quando solicitado.
4. Em modo de demonstração, escolha as paletas e importe o Equinócio. Teste cores e legibilidade no editor, pop-ups, chat e listas. A demonstração usa dados fictícios e não valida o serviço.
5. A validação online só deve ocorrer se o titular da conta decidir aceitar os riscos de um cliente não oficial. Verifique login e encerramento de sessão, DMs, permissões de canal e reconexão. Em um servidor com participantes de acordo, teste áudio de entrada e saída, câmera e compartilhamento. Não registre dados pessoais nem envie a pasta de dados.
6. Adicione dois servidores à estrela, reordene e filtre por nome. Atribua Aurora a um e Amora ao outro. Alterne entre ambos e as DMs. Feche e abra novamente. Verifique as preferências e a separação entre contas.
7. Confira consumo de memória e CPU com o Gerenciador de Tarefas na mesma máquina em repouso, rolando o histórico e em uma chamada. Registre versão do Windows, GPU, escala e duração. Não publique comparações sem medir os demais clientes com a mesma carga.
8. Encerre a sessão e o programa, desinstale e verifique o atalho, o diretório de instalação e as preferências preservadas.

## Overlay de voz na versão 0.3.4

A [verificação no Windows x64](https://github.com/setmeia76/nepocord/actions/runs/50936572439) usou uma janela de teste em outro processo e participantes fictícios. O teste confirmou que o foco permaneceu no jogo simulado, que a consulta de janela sob o cursor identificou o jogo e que a posição acompanhou mudanças de canto e tamanho. Também verificou minimização, restauração, lista vazia, jogo oculto e encerramento. A imagem do README foi capturada com dados de teste no Wine.

A suíte local isolada executou 1.073 testes de interface, núcleo sem transporte de rede, modelo, armazenamento e áudio. A [suíte do aplicativo no Windows x64](https://github.com/setmeia76/nepocord/actions/runs/50937597488) passou em mais 321 testes. No Wine, um teste de vídeo inválido excedeu o tempo limite em uma repetição. Ele passou isoladamente e na suíte completa do Windows. Ficaram de fora quatro medições de interface e quatro testes de carga ou área de transferência. Três testes adicionais de plataforma cobriram coordenadas negativas, detecção do processo em primeiro plano, cadastros antigos e jogos ocultos após atualização. Para repetir os testes de unidade no Windows, use os seguintes comandos na raiz do projeto.

```powershell
cargo test --locked -p client-core --lib -- voice_overlay:: notifications::tests
cargo test --locked -p platform --lib -- voice_overlay::
cargo test --locked -p nepocord --bin nepocord -- voice::tests backdrop::tests battery::tests
```

Os [testes dos instaladores no Windows x64](https://github.com/setmeia76/nepocord/actions/runs/50936986523) verificaram hashes, atalho, inicialização sem conta, desinstalação e preservação de um arquivo pessoal em duas máquinas virtuais limpas. A mediana de cinco amostras de memória privada na tela de login foi de 33,4 MiB para o MSI e 33,6 MiB para o EXE. O executável instalado é o mesmo. A pequena variação entre máquinas não permite recomendar um pacote pelo desempenho. No Wine, a atualização por MSI da 0.3.3 para a 0.3.4 preservou os dados locais.

Para testar em jogo, entre em uma chamada com duas pessoas e deixe o compartilhamento de atividade desligado. Ative o overlay, abra o jogo em janela sem bordas e confira se o painel acompanha quem fala, silencia o microfone ou desativa o áudio. Alterne entre os quatro cantos, mova o jogo para outro monitor e teste a opção de mostrar só quem fala. Confira se a lista continua funcionando com o Nepocord na bandeja e desaparece ao sair da chamada ou mudar o foco para outro programa.

O overlay desenha uma janela nativa, sem capturar os quadros do jogo. O trabalho em segundo plano começa com o recurso ativado e uma lista de participantes visíveis. A verificação da janela em foco ocorre a cada 125 ms enquanto há nomes a mostrar. O painel só é redesenhado quando necessário. Para medir o custo em jogo, compare o mesmo trecho, resolução, limite de FPS e número de participantes, primeiro com o painel desligado e depois ligado. Observe memória privada, CPU e tempos de quadro durante pelo menos um minuto por cenário.

As verificações automatizadas não usaram uma conta Discord, uma chamada real ou um jogo comercial. Tela cheia exclusiva e proteções de alguns jogos podem impedir a exibição.

## Temas e notificações na versão 0.3.3

Os testes da interface, do núcleo sem transporte de rede, do modelo, do armazenamento e do áudio passaram em uma compilação local isolada. Foram 1.066 testes e quatro medições de desempenho ignoradas por padrão. O teste de notificações cobre o ícone de DMs na barra normal e na recolhida, além do destino do clique. O núcleo verifica o acesso ao histórico e descarta canais silenciados, mensagens apagadas e dados da sessão anterior.

No Windows x64, os testes de reprodução podem ser executados com `cargo test --locked -p nepocord --bin nepocord -- backdrop::tests`. A verificação isolada com Wine percorreu todos os quadros dos três loops, comparou o primeiro quadro após o reinício e verificou pausa, redução de movimento e recorte da capa. O efeito Pulso usa o medidor da sessão de áudio do player e a miniatura dos controles de mídia do Windows. As capturas do README usam dados simulados.

Para conferir a integração em uma máquina com os aplicativos instalados, abra Wireless Battery e mantenha a janela do Nepocord visível. Alterne entre os vídeos, Pulso, uma paleta de cores e o alto contraste. Confira a faixa acima do avatar. Em Pulso, reproduza uma faixa, troque de álbum e pause cada player separadamente. Observe o recorte da arte, a resposta das ondas ao volume e a volta ao disco neutro quando a sessão parar. Desligue **Identificar Spotifast e Spotify** e verifique se o indicador de bateria continua independente.

A verificação local não incluiu hardware físico, login no Discord ou reprodução real no Spotify e no Spotifast.

## Tema DIO na versão 0.3.0

O teste alternou quatro aberturas da tela de login na ordem Estático, DIO, DIO e Estático. A janela tinha 1120 × 760 pixels, com economia de energia ligada, intensidade de 64% e sorteio desligado. O executável Windows x64 rodou no Wine com Xvfb e llvmpipe. Nesse ambiente a CPU também desenha os gráficos.

| Modo | RSS médio do processo | CPU média em relação a um núcleo |
| --- | ---: | ---: |
| Estático | 287,3 MiB | 45,1% |
| DIO | 297,8 MiB | 62,0% |

O RSS foi medido cinco segundos após a abertura e a CPU nos quatro segundos seguintes. A diferença de 10,5 MiB e 16,9 pontos percentuais se aplica a esse ensaio. O consumo em Windows com GPU dedicada e em chamada pode variar.

A atualização MSI da versão 0.2.1 para a 0.3.0 preservou os arquivos de teste no Wine. A abertura chegou à tela de login. O serviço de QR do Discord estava inacessível nesse ambiente. Conexão com conta real, Spotify e envio de áudio em chamada ainda precisam de validação ao vivo.

## Memória na versão 0.2.1

Para comparar 0.2.0 e 0.2.1, use o mesmo computador, tamanho de janela, escala, canal, posição de rolagem e configurações de animação. Feche o aplicativo pela bandeja antes de atualizar e use instaladores do mesmo tipo. Espere um minuto em cada etapa. Repita três vezes e compare as medianas do mesmo indicador.

1. Fora de uma chamada, deixe uma conversa de texto em foco. Registre o conjunto de trabalho privado do processo `nepocord.exe` no Gerenciador de Tarefas.
2. Role por imagens, GIFs e avatares. Volte a uma parte do canal com texto e repita a medição. Confirme que as imagens voltam ao rolar para cima.
3. Abra e feche o seletor de emojis. Verifique reações, bandeiras, sequências com tons de pele e nomes com emojis. Minimize para a bandeja, repita a leitura e restaure a janela.
4. Confirme o funcionamento da chamada, da reprodução de GIFs e da visualização ampliada depois de restaurar a janela.

Também é possível consultar o conjunto privado em MiB no PowerShell com o aplicativo aberto. Este comando apenas lê contadores do Windows.

```powershell
Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "Name='nepocord'" |
    Select-Object IDProcess, @{Name='MiB'; Expression={[math]::Round($_.WorkingSetPrivate / 1MB, 1)}}
```

O consumo pode variar com os servidores, as mensagens e o driver de vídeo. Os limites dos caches são máximos independentes. O Windows decide quando devolver páginas livres ao sistema. Durante a rolagem, uma animação que exceder o espaço disponível pode ficar na imagem estática enquanto aguarda outra tentativa.

### Medições locais sem conta

Em Linux, execute os testes de memória separadamente para medir o processo de cada cenário. A comparação usa o perfil padrão de testes e a mesma versão do compilador nas duas revisões. O teste de GIFs usa `ps` para ler o RSS do processo. Os testes de imagens registram bytes de texturas e quadros retidos. Esses números não equivalem ao conjunto privado do Windows.

```sh
cargo test --locked -p ui --lib animation_memory_workload -- --ignored --nocapture
cargo test --locked -p ui --lib still_memory_workload -- --ignored --nocapture
cargo test --locked -p ui --lib idle_artwork_workload -- --ignored --nocapture
```

### Resultados da interface

| Cenário | 0.2.0 | 0.2.1 |
| --- | ---: | ---: |
| Conversa de texto, RSS após dez quadros | 59,8 MiB | 55,4 MiB |
| Conversa de texto, pico do RSS | 75,5 MiB | 55,4 MiB |
| Rolagem com GIFs, RSS após seis segundos | 164,5 MiB | 100,5 MiB |
| Rolagem com GIFs, pico de quadros e texturas retidos | 115,4 MiB | 50,0 MiB |
| Imagens estáticas, pico de texturas | 90,0 MiB | 31,5 MiB |

O RSS é a mediana de três execuções por versão em processos isolados no Linux, sem GPU, rede, áudio ou login. As texturas são contabilizadas à parte e não devem ser somadas ao RSS. A cena de texto usou oito mensagens fictícias em português, seis servidores, painel de membros oculto, janela de 1120 × 805 e limite de textura de 8192 pixels. Os dois casos de rolagem usam os testes de carga do repositório. O caso animado percorre 12 GIFs e 60 avatares, com dois GIFs e até 20 membros por tela. Ao final, ambas as versões conservavam 50,0 MiB de quadros e texturas para a conversa. Os limites menores reduziram o pico durante a rolagem. O alocador pode manter páginas já liberadas.

### Aplicativo instalado no Wine 11

A compilação GNU x64 passou por atualização de 0.2.0 para 0.2.1 pelo MSI. O teste verificou o atalho e os arquivos instalados, abriu a tela de login e removeu o cliente preservando dados e um arquivo pessoal de teste. O instalador EXE passou por extração e comparação dos binários. O assistente do EXE não foi executado.

A mediana do RSS da tela de login passou de 301,2 para 282,7 MiB, uma redução de 18,5 MiB. Foram três aberturas por versão com janela de 1120 × 760, amostradas 12 segundos após a janela aparecer. O teste usou OpenGL por software em uma tela virtual no Linux. O resultado inclui esse ambiente de execução e serve para comparar as duas versões nele. A medição com uma conta conectada em Windows real segue pendente.

A suíte isolada no Linux passou em 713 testes de interface e 37 de armazenamento. A suíte normal pula quatro medições de desempenho. Três delas foram executadas separadamente para esta comparação. O teste de emojis confere todos os pixels dos blocos contra o arquivo original e verifica se o carregamento repete alocações.

## Recursos da versão 0.2.0

- Atualize a partir de 0.1.0, verifique favoritos e preferências. Confirme que o filtro começa em Natural e o fundo em Estático. Teste a velocidade das três animações, perda de foco e restauração da janela.
- No editor de atividade, reveja as permissões e use um aplicativo de teste seu. Preview deve manter o rascunho privado. Verifique Apply, Parar atividade, privacidade, desativação e troca de conta.
- Abra as seis atividades e copie os links. Verifique se o Discord oficial permite selecionar o canal. O jogo é executado externamente e o áudio transmitido pelo Discord oficial usa os próprios controles.
- Com fones e o teste de microfone, alterne os cinco filtros e volte a Natural. Confira os quatro pacotes de alertas. Em uma chamada de teste, peça a outro participante para confirmar que a prévia da mesa só é ouvida localmente. Verifique transmissão pelo botão de envio e interrupção ao silenciar. Confira também permissão de fala, aperte para falar e troca de canal.

## Evidências da compilação GNU 0.2.0

- Foram executados 711 testes de interface, 47 de modelo, 37 de armazenamento, 2 do processamento de áudio e 16 de extensões. O ambiente de testes Linux isolou o transporte de rede e executou o módulo de efeitos sem um dispositivo de áudio. As quatro medições de desempenho marcadas como ignoradas ficaram fora da execução.
- O executável x86_64-pc-windows-gnu foi compilado a partir do Linux, com os fontes das dependências Git obtidos nas revisões fixadas. O runtime GNU foi vinculado estaticamente. O pacote inclui o carregador x64 do WebView2.
- O teste com Wine 11 em área isolada cobriu instalação MSI, atualização da versão 0.1.0, verificação dos binários, atalho, abertura da tela inicial e desinstalação com preservação de arquivo pessoal e dados locais. O assistente EXE foi validado por extração e comparação dos arquivos. O assistente NSIS de 32 bits não foi executado nesta validação.
- Nenhuma credencial foi usada. Compatibilidade em Windows real, autenticação, mensagens, presença, jogos, áudio, câmera e compartilhamento ao vivo continuam pendentes.

## Distribuir

- Confira avisos de licença, dependências redistribuídas e os termos vigentes do Discord. Reveja as lacunas já documentadas em `THIRD_PARTY_NOTICES.md`.
- Prefira assinar o executável e o instalador com um certificado próprio antes de distribuir. Recalcule o SHA-256 sempre que o arquivo mudar.
- Em **Releases → Draft a new release**, escolha a revisão validada. Anexe o instalador, o arquivo de hashes e as notas de teste. Marque a versão como prévia enquanto a validação estiver incompleta.
- Os diretórios de compilação ficam fora do Git. Não publique configurações pessoais, cache de mensagens, gravações ou credenciais.
