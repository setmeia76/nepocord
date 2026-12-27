<p align="center"><img src="assets/brand/nepocord.png" width="88" alt="Olhos do Nepocord"></p>

# Nepocord Rust Edition

Cliente independente para usar sua conta do Discord no **Windows x64**. A interface é nativa, escrita em Rust com egui e wgpu. O programa abre seus servidores, canais e mensagens diretas na mesma janela. Não precisa de Electron, Node.js, servidor próprio ou instalação do Discord para abrir.

> **Cliente não oficial.** O Discord não patrocina nem oferece suporte ao Nepocord. O uso de clientes de terceiros pode violar os [termos do Discord](https://discord.com/terms) e resultar em restrição ou suspensão da conta. A compatibilidade pode mudar. Nunca compartilhe tokens, códigos de acesso ou a pasta de dados ao pedir suporte.

![Conversa na interface azul-marinho e rosa do Nepocord](docs/conversa.png)

*Capturas da interface renderizada em modo de demonstração com dados fictícios e sem conexão ao Discord.*

## [Nepocord 0.3.9 para Windows x64](https://github.com/setmeia76/nepocord/releases/tag/v0.3.9)

**[Baixar MSI](https://github.com/setmeia76/nepocord/releases/download/v0.3.9/Nepocord-Rust-0.3.9-Windows-x64.msi)** · [Baixar EXE](https://github.com/setmeia76/nepocord/releases/download/v0.3.9/Nepocord-Rust-0.3.9-Windows-x64-Setup.exe) · [Conferir SHA-256](https://github.com/setmeia76/nepocord/releases/download/v0.3.9/SHA256SUMS.txt)

Esta compilação inclui uma galeria com três cenários ilustrados, novas reações musicais e 28 combinações de efeitos de fala. Quando a janela fica oculta, o cliente cancela decodificações de mídia desnecessárias e descarta imagens da fila sem enviá-las à GPU. A prévia ampliada pode ser liberada após três segundos. Os avatares da chamada continuam disponíveis para o overlay.

[Conheça os três cenários](#galeria-de-cenários-ilustrados) · [Compare Pulso e Pulso 333 em vídeo](https://github.com/setmeia76/nepocord/releases/download/v0.3.9/Nepocord-Pulso.mp4) · [Veja os efeitos de fala em movimento](https://github.com/setmeia76/nepocord/releases/download/v0.3.9/Nepocord-Overlay.mp4)

Para [ver os participantes da chamada enquanto joga](#overlay-de-voz-nos-jogos), ative o overlay nas configurações de atividade.

Clique com o botão direito no **ícone das DMs** para abrir as **Notificações recentes**. Pelo teclado, dê foco ao ícone e use **Shift+F10**. Escolha uma DM ou menção para ir até a mensagem. Se o Discord informou só a contagem, o atalho abre o canal. O menu mantém até 20 itens na memória da sessão e preserva a opção de marcar tudo como lido. [Veja o menu em uma conversa de demonstração](docs/notificacoes.png).

Em **Aparência → Temas animados**, escolha **Pulso** para ver uma capa quadrada e ondas que respondem à música. Também chegaram **SIGNALIS · ASCII**, **Giorno Giovanna** e **Meimei & Meowl**.

O indicador do **Wireless Battery** mostra a carga dos periféricos no canto inferior esquerdo, acima dos controles de voz. Ele funciona com o perfil fechado e mantém a última leitura recente durante a troca de tema. Uma falha temporária dispara uma nova tentativa em dois segundos. Ative ou oculte a faixa em **Aparência → Periféricos**. Em **Aparência → Acessibilidade**, escolha alto contraste ou redução de movimento sem perder seu tema.

O menu do avatar identifica o **Spotifast** no Windows. Controle a prévia de música em **Atividade e jogos**. As leituras de bateria e a prévia local ficam no seu PC.

A versão inclui as correções de navegação, Spotify e Roblox da [revisão 0.3.1](docs/rustcord-0.4.51.md). Veja [como conferir as integrações, os limites e as mudanças do Serein e do RustCord](docs/compatibilidade-0.3.2.md).

![Prévia do tema DIO com relógio dourado e pôr do sol em uma conversa fictícia](docs/dio.png)

O fundo estático continua sendo o padrão. Veja [o tema DIO em movimento](https://github.com/setmeia76/nepocord/releases/download/v0.3.0/Nepocord-DIO.mp4) e [as medições de desempenho e os limites dos testes](docs/validacao.md#tema-dio-na-versão-030).

## Menos memória fora de chamadas

Desde a versão 0.2.1, o app carrega os emojis em blocos de 16 conforme aparecem. Imagens que saíram da tela ficam em cache por até 15 segundos. Quadros de animação sem uso são liberados após 3 segundos. Ao voltar por uma conversa, algumas imagens podem carregar de novo. O visualizador mantém o limite anterior para arquivos abertos em tamanho grande.

Confira [como medir o consumo](docs/validacao.md#memória-na-versão-021) no Windows.

## Instalar

1. Para uma instalação nova, prefira o MSI. O EXE oferece um assistente em português. Escolha um único formato. Para mudar de formato, desinstale a versão anterior primeiro.
2. Compare o SHA-256 com a linha correspondente em [SHA256SUMS.txt](https://github.com/setmeia76/nepocord/releases/download/v0.3.9/SHA256SUMS.txt). No PowerShell, use `Get-FileHash .\Nepocord-Rust-0.3.9-Windows-x64.msi -Algorithm SHA256`. Os instaladores não têm assinatura Authenticode. O Windows pode exibir um aviso de editor desconhecido.
3. Encerre outras instâncias do Nepocord e execute o instalador. Ele instala apenas para o usuário atual em `%LOCALAPPDATA%\Programs\Nepocord Rust Edition` e cria um atalho no menu Iniciar.
4. Abra o Nepocord e escolha o método de login. A interface de conversa roda nativamente. Uma janela temporária do sistema pode ser necessária para login ou verificação, incluindo CAPTCHA. Mantenha o [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) instalado.

Para atualizar, feche o programa e instale a versão seguinte do mesmo formato. O Nepocord usa atualizações manuais pelo GitHub. Para remover, desative a inicialização automática nas configurações, encerre a sessão, saia também pelo ícone da bandeja e use **Configurações → Aplicativos → Nepocord Rust Edition**. A desinstalação preserva o cache e as preferências. Em um computador compartilhado, encerre a sessão antes de remover e apague os dados locais somente se quiser perder esses dados.

## Servidores favoritos

Clique com o botão direito no ícone do servidor e escolha **Adicionar aos favoritos**. A estrela abaixo das mensagens diretas abre a lista. Também dá para marcar o servidor aberto por esse menu.

- Pesquise pelo nome, abra o servidor ou altere a ordem pelas setas. A estrela de uma linha remove o atalho.
- Para aplicar uma cor diferente a cada comunidade, abra um servidor favorito, clique na estrela da barra lateral e escolha **Tema**. **Padrão** volta a seguir a configuração geral.
- Os 24 atalhos disponíveis são salvos por conta neste dispositivo. A ordem das pastas e dos servidores no Discord permanece intacta. Canais favoritos e fixados têm listas separadas.

| Atalhos por servidor | Personalização geral |
| --- | --- |
| ![Menu de favoritos com busca, tema e setas](docs/favoritos.png) | ![Painel de aparência com as dez paletas](docs/aparencia.png) |

## Personalização

Em **Configurações → Aparência**, escolha entre dez paletas. **Nepocord** traz azul-marinho e rosa, **Aurora** combina petróleo e menta e **Amora** usa roxo e lavanda. As três são escuras. Para seguir os modos claro e escuro do Windows, use a paleta **Serein**. Também é possível ajustar cor primária, fonte, tamanho de texto e efeitos de janela.

Em **Aparência → Temas animados**, experimente **Maré Lunar**, **Céu Polar** e **Horizonte Neon**. O app desenha os três cenários sem baixar vídeos. Os antigos gradientes Aurora, Pôr do sol e Prisma foram descontinuados. Quem usava um desses gradientes começa em **Estático** e mantém as outras preferências. A paleta de cores Aurora continua disponível. As animações pausam sem foco. Alto contraste e redução de movimento suspendem os fundos animados sem apagar a escolha.

### Galeria de cenários ilustrados

Em **Aparência → Temas animados**, selecione uma miniatura. Cada cenário tem cores próprias para painéis, menus e botões. Trocar de cenário restaura a paleta correspondente sem alterar a sua configuração salva. As ilustrações foram geradas para o projeto com o auxílio de IA. O aplicativo desenha os efeitos em Rust sobre uma única imagem do cenário ativo.

| Sakura ao Entardecer | Trem Noturno | Eclipse Solar |
| --- | --- | --- |
| ![Templo ao entardecer](assets/ambience/sakura-thumb.jpg) | ![Estação no canal](assets/ambience/rain-thumb.jpg) | ![Eclipse sobre as dunas](assets/ambience/eclipse-thumb.jpg) |
| Pétalas e lanternas | Chuva e reflexos na água | Coroa de luz e brasas |

### Pulso e Pulso 333

Os dois modos adaptam a sensibilidade visual ao volume recente, sem mudar o som. Os graves lançam impulsos pelas ondas, os agudos acendem partículas e o equalizador marca os picos antes de recuar. O Pulso 333 também ganhou linhas angulares e barras em grupos de três.

Em **Atividade e jogos**, ative **Identificar Spotifast e Spotify**. Inicie a reprodução no aplicativo para Windows e escolha **Pulso** em **Aparência → Temas animados**. O fundo muda de cor a cada álbum. A capa fica em um quadrado no centro da conversa. Se o Windows não fornecer a imagem, aparece um disco.

Em **Pulso 333**, a capa fica em preto e branco e os graves movimentam a moldura vermelha. A conversão acontece quando a capa chega, fora da renderização. Ao trocar de tema, as cores anteriores da interface voltam. Os dois modos respeitam as opções de alto contraste e redução de movimento.

![Pulso 333 em uma conversa de demonstração com capa fictícia e níveis de áudio simulados](https://raw.githubusercontent.com/setmeia76/nepocord/v0.3.8/docs/pulso-333.png)

**Se o aplicativo fechar ao abrir**, encerre o Nepocord, inclusive na bandeja. Na instalação padrão, pressione **Win + R** e execute o comando abaixo. Ele desativa o Pulso ou o Pulso 333 salvo e mantém as outras preferências. Você pode reativar o tema em Aparência.

```text
"%LOCALAPPDATA%\Programs\Nepocord Rust Edition\nepocord.exe" --sem-pulso
```


| Faixa de áudio | Efeito |
| --- | --- |
| Subgraves | O brilho do fundo se expande e contrai |
| Graves | A capa pulsa e emite ondas de choque |
| Médios | As ondas na base da tela acompanham a música |
| Agudos | Partículas se acendem ao redor da capa |

O equalizador circular combina as faixas. Você pode desligar cada camada separadamente. O ajuste de intensidade controla o conjunto. A qualidade **Econômico**, **Equilibrado** ou **Ultra** vale também para os efeitos de fala neste PC. O Pulso reduz o ritmo durante o silêncio e pausa quando a janela perde o foco.

Por padrão, a análise usa apenas o áudio do Spotify ou Spotifast. A leitura por aplicativo requer suporte do Windows ao loopback por processo, disponível a partir da build 20348. Se as frequências não estiverem disponíveis, o Pulso tenta acompanhar o volume do player. O indicador nas configurações mostra qual leitura está ativa.

**Usar todo o áudio do PC** é opcional e vem desligado. Ao ativá-lo, a animação reage também a jogos, vídeos e chamadas na saída padrão do Windows. A análise é local, dispensa o microfone e não salva o áudio nem envia a capa ao Discord.

Os vídeos **SIGNALIS · ASCII**, **Giorno Giovanna** e **Meimei & Meowl** são loops locais sem áudio. O app reutiliza uma textura e prepara só o próximo quadro. Os vídeos rodam a até 10 quadros por segundo. O modo econômico limita os vídeos e o DIO a 5 e o Pulso a 10. O ajuste de duração de 4 a 60 segundos controla o ciclo visual de Pulso e DIO.

**DIO · The World** mostra a hora local do computador no relógio analógico. O controle de ciclo regula as partículas e o brilho da estrela. A hora acompanha o sistema. O app carrega uma textura ao ativar o tema e a libera ao trocar de fundo. Não há reprodução contínua do vídeo.

Com **Parar o tempo aleatoriamente** ligado e intensidade acima de zero, há uma chance em 100.000 por segundo de animação em foco. **Testar parada do tempo** permite experimentar o efeito com o sorteio desligado. A interface fica em preto e branco e o fundo para por 1 a 15 segundos, com padrão de 5. Use **Retomar o tempo** para encerrar antes. O relógio volta à hora atual. Mensagens, chamadas e mídia continuam funcionando.

Em **Configurações → Temas**, use o criador, importe ou exporte pacotes. Um tema externo ativo tem prioridade sobre as paletas por servidor. Para voltar à troca automática, selecione uma paleta interna em Aparência. Nas mensagens diretas e no editor de aparência vale a configuração geral.

Experimente o [Equinócio](examples/temas/equinocio.serein-extension), um arquivo de exemplo editável com cores claras e escuras. Salve o arquivo original e importe em Temas. O formato compatível com Serein preserva a extensão `.serein-extension`. A [referência do formato](docs/theme-api.md) descreve cores, imagens, espaçamento e bordas. Instale extensões apenas de fontes de confiança e revise as permissões.

| Pulso com capa fictícia e volume simulado | SIGNALIS · ASCII |
| --- | --- |
| ![Capa quadrada e ondas em uma conversa](docs/pulso.png) | ![Olho em arte ASCII ao fundo](docs/signalis.png) |
| **Giorno Giovanna** | **Meimei & Meowl** |
| ![Giorno em uma conversa de demonstração](docs/giorno.png) | ![Meimei e Meowl na neve](docs/meimei.png) |

## Overlay de voz nos jogos

1. Em **Configurações → Atividade e jogos → Overlay nos jogos**, ative **Mostrar participantes da chamada**.
2. Escolha um dos quatro cantos, o tamanho de 75% a 200% (padrão de 125%) e a opacidade de 40% a 100%. Para esconder a lista durante o silêncio, ative **Mostrar só quem está falando**.
3. Entre em uma chamada e traga o jogo para a frente. Prefira o modo janela ou janela sem bordas. Se o jogo não aparecer na lista, volte a **Atividade e jogos**, clique em **Adicione-o!** e selecione o jogo aberto.

A foto e o nome ficam em uma linha sem fundo. Um aro indica quem está falando. Os ícones riscados indicam microfone ou áudio desativado.

Em **Atividade e jogos → Efeitos ao falar**, escolha **Sakura**, **Cristais**, **Equalizador**, **Fogo**, **Raios**, **Órbita**, **Corações** ou **Sem efeito**. Combine com **Neon**, **Pixel Art**, **HD** ou **Minimalista** e confira a prévia. O Equalizador é uma animação de fala. O compartilhamento do efeito não transmite níveis do microfone. Desative **Mostrar efeitos de fala** para manter apenas o indicador de fala. A redução de movimento e o alto contraste também pausam os efeitos.

![Sete efeitos de fala em HD, Pixel Art, Neon e Minimalista com avatares de demonstração](docs/overlay-0.3.9.png)

A escolha começa local. Para que outras pessoas a vejam, confira o texto e clique em **Compartilhar efeito**. O app acrescenta um marcador como `[Nepo:Sakura.Neon]` ao seu status. Esse texto é visível no Discord oficial. Para os novos efeitos, use a 0.3.9 ou mais recente nos dois lados. Em chamadas de servidor, o cliente também aproveita as atualizações de presença dos participantes, mesmo quando a lista de membros está fechada. A exibição depende da entrega da presença pelo Discord. Status invisível, bloqueios e preferências de acessibilidade podem impedir a exibição. Ao trocar de efeito ou estilo, compartilhe novamente. **Remover do status** tira o marcador e preserva o restante do texto e seu prazo de expiração.

A conta com ativação privada encontra o **Nepocord ADM** em **Configurações → Bater papo**. Escolha uma paleta ou duas cores próprias e ligue ou desligue o selo. **Compartilhar visual** inclui o perfil e o efeito de fala em um único marcador. A opção de compartilhar apenas a fala substitui o visual publicado. Os cosméticos aparecem em perfis compatíveis. A assinatura oficial e as permissões do Discord permanecem as mesmas.

O overlay mostra até oito nomes conforme o espaço disponível. Quem fala tem prioridade. A indicação **+N** conta os demais participantes. Os cliques passam para o jogo. O painel some ao sair do jogo, trocar de janela ou encerrar a chamada.

O Nepocord reconhece alguns jogos automaticamente e respeita os jogos ocultos. Você pode deixar o compartilhamento de atividade desligado. O painel usa uma janela separada do Windows e não injeta código no jogo. Alguns jogos protegidos e o modo de tela cheia exclusiva podem impedir a exibição. Se transmitir ou gravar o monitor inteiro, os nomes podem aparecer na gravação.

## Atividade e jogos

Em **Configurações → Atividade e jogos**, revise o compartilhamento e a lista de jogos detectados. Para criar uma atividade própria, selecione **Ver extensão e permissões**, revise as permissões de presença e armazenamento de **Custom Rich Presence** e habilite a extensão incluída. Abra **Editar atividade**, use o ID de um aplicativo seu do [portal do Discord](https://discord.com/developers/applications), preencha o texto e confira em **Preview**. Use **Apply presence** para solicitar a exibição e **Parar atividade** para removê-la. A privacidade da conta e o compartilhamento precisam permitir a exibição. O editor da extensão está em inglês.

Dentro de uma chamada, clique no botão de atividades. Também é possível abrir o catálogo em **Atividade e jogos**. Há atalhos para Watch Together, Chess in the Park, Blazing 8s, Putt Party, Sketch Heads e Bobble League. O botão de copiar guarda o link público da atividade na área de transferência.

Os jogos rodam **no Discord oficial**. O Nepocord abre o [link da atividade](https://docs.discord.com/developers/activities/development-guides/growth-and-referrals) no navegador. Entre na conta se solicitado e selecione a chamada no Discord. A disponibilidade depende da atividade, da conta e das permissões do canal. O atalho não cria convites nem envia mensagens. Se o Discord assumir a chamada, use os controles de voz dele. Os efeitos do Nepocord só processam áudio transmitido por este cliente.

O menu da sua conta pode exibir Spotify e jogo juntos. Para ouvir e exibir uma música, vincule o Spotify em Conexões no Discord, habilite a exibição de atividade e saia do modo Invisível. O cartão depende dos dados de reprodução disponibilizados pela conexão. Uma prévia local não confirma que outras pessoas receberam a presença.

## Voz e sons

Para importar, escolha um MP3, WAV, FLAC ou OGG de até 4 segundos e 4 MiB, em mono ou estéreo. A conversão para mono de 48 kHz roda fora da interface. Os sons ficam em `sounds` na pasta de dados deste dispositivo e são compartilhados entre as contas locais. Remover um som preserva o arquivo de origem.

Em **Configurações → Voz e Vídeo**, use fones e o teste de microfone para ouvir antes de entrar na chamada.

- **Efeitos de voz** permite escolher Robô, Rádio, Trêmolo, Cristal, Lo-fi, Esquilo, Gigante, Pato, Alienígena, Fantasma ou Gelatina e regular a intensidade. Escolha Natural para desativar. A seta do microfone também abre os controles.
- **Mesa de sons** tem seis efeitos curtos, quatro espaços para sons pessoais e volume próprio. **Ouvir só aqui** reproduz uma amostra local. **Tocar na call** mistura o som ao áudio enviado pelo microfone. É preciso estar na chamada, ter permissão para falar e manter o microfone aberto. Se usar aperte para falar, mantenha a tecla pressionada. Silenciar interrompe o efeito.
- **Sons locais da chamada** muda os alertas de entrada, saída, toque e outros eventos. Compare Original, Vidro, Arcade e Suave. Escolha Entrada, Saída, Silenciar ou Toque e use **+ Adicionar som** para definir uma exceção local. Remova a exceção para ouvir o pacote selecionado. Em **Notificações**, ajuste o volume e os eventos habilitados.

As escolhas de som, filtro e animação ficam salvas neste dispositivo. O processamento do filtro é local e não cria gravações.

| Controles de voz | Atalhos de atividades |
| --- | --- |
| ![Filtros, mesa de sons e pacotes de alertas](docs/voz.png) | ![Atividades na tela Atividade e jogos](docs/atividade.png) |

## Conversas e dados

A base inclui tópicos, fóruns, reações, anexos, pesquisa, rascunhos, canais de voz, chamadas, câmera e compartilhamento de tela. O funcionamento depende do serviço, das permissões e dos dispositivos. Esta versão não certifica compatibilidade com todas as funções nem consumo específico de memória.

O banco SQLite local fica em `%LOCALAPPDATA%\nepocord-rust` por padrão. Pode conter conversas em cache e rascunhos. A sessão usa o gerenciador de credenciais do sistema. Em sistemas sem cofre, a base admite armazenamento em arquivo privado com aviso. Não sincronize essa pasta nem a inclua em relatórios. O tema se aplica à interface do Nepocord. Janelas do Windows, desafios web e o aplicativo oficial do Discord têm aparência própria.

## Compilar no Windows x64

Use Git, Rustup, Visual Studio Build Tools com C++ para desktop e Windows SDK, CMake, LLVM com libclang, NASM, Perl e NSIS 3.11. A versão do Rust vem de `rust-toolchain.toml`. O primeiro build baixa dependências e submódulos de revisões fixadas.

```powershell
cargo test --locked -p model -p local-store -p ui --lib --no-fail-fast
cargo test --locked -p discord-voice --lib audio::studio::tests
cargo test --locked -p extensions --test sandbox
cargo xtask package
```

O instalador EXE fica em `dist-installer`. O programa para distribuição usa `--no-default-features`. Para explorar a interface sem conta, execute `cargo run --locked -p nepocord --features demo -- --demo` com dados separados de desenvolvimento.

No Windows, disponibilize `candle.exe` e `light.exe` do WiX 3.14 no PATH e execute `cargo xtask msi target/release/nepocord.exe` para gerar o MSI a partir do mesmo executável MSVC.

Para montar o MSI no Linux com `wixl` e `msitools` 0.106, use o comando abaixo com os caminhos dos arquivos x64. Na compilação GNU, inclua o carregador da mesma versão de `webview2-com-sys` usada no build. Verifique as importações PE e inclua também as DLLs de runtime necessárias se não tiver vinculado o runtime GNU estaticamente. Em MSVC, o carregador é vinculado estaticamente e esse último argumento deve ser omitido.

```sh
cargo xtask msi caminho/nepocord.exe caminho/WebView2Loader.dll
```

O [workflow Windows](.github/workflows/windows.yml) compila a versão x64 em um runner Windows, executa testes e verifica instalação silenciosa, integridade do executável, atalho e remoção. O artefato inclui o instalador EXE e seu SHA-256. A publicação de uma release é manual. Veja o [roteiro de validação](docs/validacao.md).

## Origem e licenças

O fundo do tema DIO usa um quadro do vídeo *Dio Brando JoJo 1920x1080 Live Wallpaper*. A arte e o personagem pertencem aos respectivos titulares. A licença do código não cobre esses elementos.

Esta edição substitui o projeto de chat em Electron. A versão antiga continua na branch [legacy/nepocord-electron](https://github.com/setmeia76/nepocord/tree/legacy/nepocord-electron). As duas edições podem coexistir no computador. O chat antigo tinha contas e mensagens próprias, que não migram para o Discord. A marca e a paleta partem do [Nepocord original](https://github.com/setmeia76/nepocord/tree/e958e6a30808747f6c57beaceba71cb80d017a76).

O cliente é uma adaptação do [Serein](https://github.com/ViceVerse-cz/Serein/tree/fb2faa47dda757081eb0eef2c2d2f8b6c2183ca0), sob [MIT](LICENSE-MIT) ou [Apache-2.0](LICENSE-APACHE). As mudanças incluem identidade, paletas, atalhos para servidores, temas por servidor, diretórios de dados, atualizações e instalador. O [RustCord](https://github.com/VRonGitHub/RustCord/tree/7658d46aada43ee0cee23c7001d11459cff39b86) foi consultado para comparar recursos e personalização. Nenhum código foi importado diretamente desse repositório. Os componentes de terceiros conservam suas próprias licenças. Consulte [os avisos](THIRD_PARTY_NOTICES.md).
