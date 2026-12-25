# Compatibilidade e verificações da versão 0.3.5

## Conversas, chamadas e convites

Quando o Discord inclui a própria conta nos destinatários de uma conversa privada, o Nepocord a exclui antes de montar o título e verificar se a chamada é entre duas pessoas. O tratamento vale tanto ao entrar na conta quanto ao criar uma conversa. Em grupos, os demais integrantes continuam na lista.

Se o Discord responder com o código 10008 ao aceitar um convite, o Nepocord orienta a conferir a conta no cliente oficial. Esse código sozinho não confirma que o convite venceu. Outros tipos de requisição preservam o tratamento anterior.

Na comparação com o [RustCord até 903f63e](https://github.com/VRonGitHub/RustCord/compare/a60c11249aa64c810834b555ae2757b83ce6bb2a...903f63ee0d05425a76751754e5fddbc4da483e98), incluindo a [versão 0.4.59](https://github.com/VRonGitHub/RustCord/releases/tag/v0.4.59), revisamos os casos de [destinatários](https://github.com/VRonGitHub/RustCord/commit/ea911136afd6f61082a26bc5ea0e12e86fb42060), [convites](https://github.com/VRonGitHub/RustCord/commit/1366248da8893e64accef8f27d3a19fff23f2304) e [economia de recursos](https://github.com/VRonGitHub/RustCord/commit/fab62e2c3609221174bc2f113a1dde0e86f4756a).

## Notificações e janela

A comparação com o [Serein até cd990c4](https://github.com/ViceVerse-cz/Serein/compare/2d0fbfc0e2e2a0300e81b8697f570ed8b79ce682...cd990c470fd2ab6740ddde8c969353896c6d3051) inclui a [nightly 144](https://github.com/ViceVerse-cz/Serein/releases/tag/v1.0.0-nightly.20261225.144) e dois commits posteriores. Adaptamos as correções de [notificações de tópicos](https://github.com/ViceVerse-cz/Serein/commit/4ffd86cb4d3660ce22eab1f741bad0e3009dfc3a) e [transparência ao iniciar maximizado](https://github.com/ViceVerse-cz/Serein/commit/4dfcdc51abda0ee958657146c0a52bbe7bc43158).

- Silencie um tópico seguido e confira o contador e os alertas. Retire o silêncio, silencie a categoria e repita o teste. Um silêncio temporário deve expirar sem depender de uma nova mensagem.
- No Windows, ligue a transparência, maximize a janela, saia e abra de novo. Confira o fundo antes de redimensionar. O cliente limpa a superfície de composição na primeira exibição. O resultado visual depende do Windows e do driver.
- Para comparar o consumo de memória, abra uma conversa com imagens, minimize por pelo menos 20 segundos e acompanhe a memória privada do processo. A limpeza usa os mesmos prazos da bandeja e não encerra a chamada. O valor varia conforme a conversa, os drivers e o sistema.

## Preferências pessoais

O instalador público é o mesmo para todas as contas. Controles de estilo e mídia de uma edição pessoal exigem uma ativação local e a conta autenticada correspondente. Sem ativação, na demonstração ou ao trocar de conta, o cliente não aplica esses recursos. A ativação fica separada dos arquivos do aplicativo, sem alterar as credenciais. Não inclua a pasta de dados em relatos de erro.

As personalizações visuais são locais. Imagens e cartões compartilhados aparecem como anexos comuns, sujeitos às permissões do canal. A ativação não altera a assinatura, as permissões ou os limites do Discord. O envio de uma imagem com legenda respeita a limpeza de links e preserva o rascunho original. Se a resposta escolhida mudar durante a preparação, o envio é interrompido para revisão.

## Testes de regressão

Os testes usam dados sintéticos. Os casos de convite usam um servidor HTTP local. Para repetir os principais testes a partir do código-fonte, execute os comandos na raiz do projeto.

```powershell
cargo test --locked -p client-core --lib -- personal:: thread_alerts_follow unmuting_a_followed_post
cargo test --locked -p ui --lib -- personal artwork_restores
cargo test --locked -p discord-protocol -p discord-gateway -p discord-api --lib -- private_channels_exclude_the_local_account created_direct_message_counts_only_the_peer unknown_message_on_invite_acceptance
```

Esses testes não simulam a composição gráfica de um PC físico nem verificam uma chamada real com o serviço.
