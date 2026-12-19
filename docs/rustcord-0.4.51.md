# Nepocord 0.3.1 e RustCord 0.4.51 beta 1

Comparei o [Nepocord 0.3.0](https://github.com/setmeia76/nepocord/tree/v0.3.0) com o RustCord [0.4.50 estável](https://github.com/VRonGitHub/RustCord/releases/tag/v0.4.50) e a [0.4.51 beta 1](https://github.com/VRonGitHub/RustCord/releases/tag/v0.4.51-beta.1) no commit [d991045](https://github.com/VRonGitHub/RustCord/commit/d991045ff66cb505406a5b6ec7c4b905bedb8d85). Esta revisão do Nepocord para Windows x64 trata da navegação e da atividade no menu da conta.

| Área | RustCord | Nepocord 0.3.1 |
| --- | --- | --- |
| Início | [Barra lateral](https://github.com/VRonGitHub/RustCord/blob/d991045ff66cb505406a5b6ec7c4b905bedb8d85/apps/rustcord/src/ui/sidebar.rs) com botão de início e lista de servidores | Mantém os olhos do Nepocord e os favoritos. O indicador de seleção cabe por inteiro na barra. A busca e a faixa de Amigos ficam alinhadas. Com a barra oculta, o botão de servidores reaparece ao lado da busca ou no cabeçalho do servidor. |
| Jogos | [Identificação de processos](https://github.com/VRonGitHub/RustCord/blob/d991045ff66cb505406a5b6ec7c4b905bedb8d85/apps/rustcord/src/games.rs) pelo catálogo público do Discord, sistema e executável | O detector do Windows usa o [catálogo de desktop](https://cdn.discordapp.com/detectables/games-v1.json). A API antiga ainda respondia e continua atendendo às menções de jogos. O novo catálogo tinha 4,5 MB contra 13,5 MB na consulta anterior, antes de compressão. Essa diferença de tamanho não mede a RAM. |
| Roblox | O catálogo inclui dois executáveis de jogador | Reconhece RobloxPlayerBeta.exe e Roblox.exe mesmo antes de carregar a lista. Ignora o launcher e o Studio como jogadores. Respeita jogos ocultos, limita a detecção à sessão atual do Windows e continua verificando processos quando outro cliente ocupa o canal de Rich Presence. |
| Música | O [Spotify](https://github.com/VRonGitHub/RustCord/blob/d991045ff66cb505406a5b6ec7c4b905bedb8d85/crates/discord/src/spotify.rs) usa a conta conectada. A beta usa [controles de mídia do Windows](https://github.com/VRonGitHub/RustCord/blob/d991045ff66cb505406a5b6ec7c4b905bedb8d85/crates/nowplaying/src/windows.rs) para o SoundCloud. | Mantém o caminho da conta conectada, com verificação de sessão privada. Se faltar a faixa, pode mostrar uma prévia local do app Spotify pelos controles do Windows. O jogo e a faixa podem aparecer juntos. |
| Voz, vídeo e outras novidades | A [beta](https://github.com/VRonGitHub/RustCord/compare/v0.4.50...v0.4.51-beta.1) traz seleção da região de voz mais próxima, ajustes de jitter e recuperação de vídeo no Go Live, SoundCloud, modo streamer e tradução automática. | Essas mudanças da beta ficam fora desta correção. Avaliar voz e vídeo separadamente com duas contas e medições de latência, perda e uso de CPU. |

## Menu da conta

![Jogo detectado e faixa do Spotify com a indicação Prévia local](previa-local.png)

*Interface do Nepocord renderizada com dados simulados. A indicação “Prévia local” diferencia a faixa lida no PC das atividades da conta.*

## Como conferir no Windows

1. Entre com uma conta on-line. Abra Amigos e teste a busca e o botão de início. Oculte a barra de servidores e use o ícone de servidores à esquerda da busca para voltar.
2. Toque uma música no aplicativo Spotify do Windows. Abra o menu do seu avatar com a janela em primeiro plano. Se faltar a atividade vinculada, procure **Prévia local**. O controle de mídia precisa identificar o Spotify e informar a faixa em reprodução. Uma aba do navegador ou um ícone na barra de tarefas não basta.
3. Com o compartilhamento de jogos desligado, marque **Ver jogos só neste PC** no menu e entre em uma experiência do Roblox. Esse modo reconhece Roblox e jogos cadastrados. A opção vale para a sessão. Fechar o menu, trocar de conta ou ficar invisível interrompe a prévia. Pausar a faixa ou fechar o jogo deve remover o respectivo item na próxima consulta.
4. Para compartilhar jogos, use **Configurações → Atividade e jogos** e confira também a privacidade da conta Discord. Para o Spotify, conecte a conta e habilite a exibição de música no Discord. Confirme a visibilidade com outra conta. **Prévia local** nunca envia os dados de reprodução ou do jogo ao Discord.

A prévia consulta dados locais a cada quatro segundos enquanto o menu está aberto e a janela tem foco. Com o compartilhamento ativado, a detecção de jogos em segundo plano verifica os processos a cada cinco segundos. A lista de jogos tem cache de 24 horas. A verificação com dados simulados e o catálogo real não substitui uma partida com Spotify em um PC Windows.

## Custo do catálogo

A lista baixada tinha 25.783 jogos válidos e 11.102 caminhos distintos reconhecidos pelo índice do Windows. O carregador lê uma entrada de cada vez, dimensiona as tabelas pelo número de executáveis e move os dados para gravar o cache sem clonar a lista.

Medi o processo de teste isolado em Linux x64 com o mesmo JSON e o mesmo perfil de compilação de testes. Cada execução leu os bytes, decodificou os dados, montou o índice e descartou a lista e os bytes, mantendo o índice vivo. Os números abaixo são as medianas de três processos por variante, segundo `/proc/self/status`.

| Memória do processo de teste | Antes das otimizações do catálogo | Depois |
| --- | ---: | ---: |
| Pico de memória residente | 19,1 MiB | 17,0 MiB |
| Memória residente só com o índice e o ambiente de teste | 13,2 MiB | 11,4 MiB |

A comparação é entre duas implementações do leitor da 0.3.1 com o catálogo novo. Não mede o aplicativo completo, o consumo de uma chamada ou o efeito do cache em disco.
