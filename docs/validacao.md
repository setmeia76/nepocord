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
