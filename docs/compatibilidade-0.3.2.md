# Aplicativos e acessibilidade na versão 0.3.2

## Bateria no canto inferior esquerdo

Com o [Wireless Battery do cngksy](https://github.com/cngksy/wireless-battery/tree/b5da332d3726424cb80945d3182dfd3aa7e0aef5) aberto, confira os dispositivos **acima dos controles de voz**. O indicador vem ligado em **Configurações → Aparência → Periféricos**. Funciona com o perfil fechado e até no status Invisível. A bateria fica fora das atividades, do perfil e das mensagens do Discord.

![Indicador com headset a 82% e mouse carregando a 34% acima dos controles de voz](bateria.png)

*Exemplo com dados simulados.* Passe o mouse sobre uma leitura ou use o teclado para conferir o nome completo, o carregamento e o tempo desde a medição. O raio indica carregamento. Se a faixa não aparecer, confira se o monitor está aberto e se há um dispositivo acordado com leitura recente.

O Nepocord verifica a [janela de controle](https://github.com/cngksy/wireless-battery/blob/b5da332d3726424cb80945d3182dfd3aa7e0aef5/rust/src/taskbar.rs) e lê o [histórico](https://github.com/cngksy/wireless-battery/blob/b5da332d3726424cb80945d3182dfd3aa7e0aef5/rust/src/history.rs) e os [nomes de dispositivos](https://github.com/cngksy/wireless-battery/blob/b5da332d3726424cb80945d3182dfd3aa7e0aef5/rust/src/remembered.rs) em `%LOCALAPPDATA%\Wireless Battery`. Na falta do nome, mostra um número local que pode mudar. O indicador omite as chaves de hardware e os caminhos. Não há acesso direto ao hardware.

A consulta roda fora da interface a cada 30 segundos com a janela visível, ou a cada minuto se o monitor estiver fechado. O Nepocord suspende as consultas ao minimizar, enviar para a bandeja ou desligar a opção. Cada consulta examina até 64 entradas e lê até 32 históricos e um arquivo de nomes de até 64 KiB cada. Aparecem até seis dispositivos.

O monitor pode manter a mesma amostra por 20 minutos. Uma leitura pode continuar visível após desconectar um periférico. O Nepocord ignora registros futuros, inválidos ou com mais de 30 minutos.

## Música e jogos

Abra o menu do avatar com o Nepocord em primeiro plano. Em **Configurações → Atividade e jogos → Prévia local**, a opção **Identificar Spotifast e Spotify** vem ligada. É possível desligá-la sem alterar a detecção de jogos, a bateria ou as conexões da conta.

| Aplicativo | O que aparece | Como conferir |
| --- | --- | --- |
| [Spotifast](https://github.com/crmne/spotifast/tree/8ded37c6c07a41f2639e957a45b5d454eafee6e6) | “Aberto” quando os controles estão disponíveis. Título e artista quando o Windows identifica a sessão e fornece os metadados de reprodução | Toque uma faixa, pause e retome. Se a atividade do Spotify já mostrar a mesma faixa, a linha do Spotifast indica “Em reprodução”. |
| Spotify e Roblox | A atividade da conta ou uma prévia local identificada | O compartilhamento de jogos continua separado. Para conferir Roblox e jogos cadastrados sem compartilhar, marque **Ver jogos só neste PC** no perfil. |

A prévia não publica informações no Discord. Para compartilhar músicas, configure a conexão oficial do Spotify e a exibição de atividade no Discord. A presença pública depende da conta e das permissões. Uma aba de navegador ou um ícone na barra de tarefas não comprova que uma faixa está tocando.

A integração com o [Fastframe](https://github.com/crmne/fastframe/blob/v0.19.0/crates/fastframe-now-playing/src/windows.rs) reconhece a janela de controle do Spotifast e usa as sessões de mídia do Windows para validar a reprodução. Aplicativos sem sessão compatível podem aparecer apenas como abertos.

A prévia de música é consultada fora da interface, quatro segundos após a consulta anterior terminar, enquanto o menu está aberto, a janela está visível e em foco e a conta está conectada. Fechar o menu, minimizar, trocar de conta ou ficar invisível descarta o resultado pendente.

## Acessibilidade

Em **Configurações → Aparência → Acessibilidade**, ative **Alto contraste** para substituir fundos transparentes e reforçar texto e bordas. **Reduzir movimento** pausa o fundo animado e os GIFs de avatar e reduz as transições dos controles. Ambas as opções preservam o tema anterior. A busca de configurações aceita “contraste” e “movimento”. Use Tab para percorrer os controles e Espaço para alternar uma opção.

## Revisão das bases

- [Serein, alterações desde a base do Nepocord](https://github.com/ViceVerse-cz/Serein/compare/fb2faa47dda757081eb0eef2c2d2f8b6c2183ca0...2d0fbfc0e2e2a0300e81b8697f570ed8b79ce682) alterou a bandeja no compositor Umbriel do Linux e as instruções do Homebrew no macOS. Nenhuma das duas mudanças exige uma correção no pacote Windows.
- [RustCord, oito commits após a 0.4.51 beta 1](https://github.com/VRonGitHub/RustCord/compare/d991045ff66cb505406a5b6ec7c4b905bedb8d85...a60c11249aa64c810834b555ae2757b83ce6bb2a) revisou chamadas, tópicos, horários, a indicação de presença no celular, a prévia de transmissão e a bandeja no Linux. O Nepocord já trata os códigos 4014 e 4022 em mudanças de servidor de voz, exige conexão antes de entrar em chamada, aceita duplo clique e lê tópicos no evento READY. O seletor de horário valida o deslocamento UTC. A identificação de presença no celular agora também tem descrição em texto. A prévia da própria transmissão não foi portada nesta versão.

O código legado que instalava pacotes do Serein foi removido. A página de atualização aponta para as [releases do Nepocord](https://github.com/setmeia76/nepocord/releases). Instale uma única variante, mantendo o formato MSI ou EXE já em uso.

## Verificação da versão

- 808 testes passaram no ambiente local de interface, preferências, armazenamento e áudio. Quatro medições opcionais de desempenho ficaram fora dessa execução.
- Foram feitas 28 verificações com executáveis Windows no Wine, incluindo janelas de controle simuladas, duas leituras recentes, descarte de uma amostra antiga e distinção entre o jogo Roblox e o instalador.
- A interface foi conferida com dados de exemplo, tema padrão e alto contraste. O teste da barra lateral cobre seis dispositivos, nomes longos, a largura mínima e a opção de desativar o indicador.
- A validação não usou periféricos físicos, uma conta real do Discord ou reprodução ao vivo no Spotifast. A compatibilidade depende do formato dos arquivos do monitor e das sessões de mídia do Windows.
