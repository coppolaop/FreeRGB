# FreeRGB

**Iluminação, resfriamento e atalhos em um só aplicativo para Windows.**

O FreeRGB reúne o controle RGB de dispositivos compatíveis, perfis de iluminação e monitoramento térmico em uma interface em português. Detecta os controladores disponíveis no computador e apresenta seus canais para configuração individual.

Aplicativo desktop para **Windows x64**, desenvolvido em **Rust e Tauri 2**, com interface incorporada ao executável.

## O que você pode fazer

### Personalizar a iluminação

- Escolher entre **onda arco-íris, cor fixa, respiração, ciclo de cores, piscar e alternar duas cores**.
- Selecionar duas cores para uma transição suave e contínua entre ambas.
- Ajustar o brilho global e individual, além da velocidade dos efeitos.
- Fazer dispositivos e canais seguirem o efeito global ou receberem efeitos próprios.
- Ligar e desligar a iluminação e escolher quais canais o aplicativo controla.
- Testar saídas com uma cor fixa ou uma sequência de cores, sem alterar o perfil salvo.

### Organizar seus perfis

- Criar, renomear e alternar perfis de iluminação.
- Exportar e importar perfis em **JSON** para backup e compartilhamento.
- Manter ajustes associados ao dispositivo, mesmo quando ele é desconectado ou a ordem de detecção muda.
- Retomar os ajustes salvos quando um dispositivo compatível é reconectado.

### Acompanhar e controlar o resfriamento

- Consultar **temperaturas e rotações** dos controladores reconhecidos.
- Escolher controle automático do hardware, perfil equilibrado, curva personalizada ou velocidade fixa, conforme o canal.
- Selecionar sensores de temperatura e nomear os grupos de ventilação.
- Configurar curvas com dois a sete pontos e selecionar modos de bomba quando disponíveis.
- Identificar canais de ventoinhas com um teste temporário e restauração ao final.
- Manter o motor térmico ativo com a janela fechada e o aplicativo na bandeja.

O controle térmico aplica limites de segurança e pode aumentar a velocidade para proteger o sistema. Um supervisor separado tenta recuperar o controle dos canais se o motor parar de responder. A recuperação depende da comunicação com o hardware e seus drivers.

### Usar botões e atalhos

- Atribuir teclas **F1 a F12** para avançar o perfil, alternar a iluminação ou silenciar o microfone e a saída de áudio padrão do Windows.
- Associar botões laterais **4/5** e teclas extras **F13 a F24** a troca de perfil ou aumento de brilho, por dispositivo HID elegível.
- Usar botões dedicados de perfil, brilho e trava da tecla Windows nos periféricos com integração nativa compatível.
- Personalizar as cores dos indicadores de trava da tecla Windows e de mute do microfone nas integrações que oferecem esses recursos.

As funções dependem do protocolo e dos eventos enviados pelo dispositivo. O reconhecimento de um botão HID não implica suporte ao RGB ou a outros controles proprietários. Os atalhos de teclado preservam a função original das teclas.

### Adaptar o aplicativo à sua rotina

- Escolher tema **claro, escuro ou seguindo o sistema**.
- Iniciar com o Windows, diretamente na bandeja.
- Consultar os canais reconhecidos e as mensagens de diagnóstico em **Configurações**.
- Detectar conexões, desconexões e falhas automaticamente, preservando os ajustes salvos.

## Primeiros passos

Baixe o ZIP da versão desejada em [Releases do GitHub](https://github.com/coppolaop/FreeRGB/releases), extraia todo o conteúdo em uma pasta com permissão de escrita e abra `FreeRGB.exe`. Mantenha `PawnIOLib.dll` ao lado do executável. Cada release inclui um arquivo `.sha256` para conferir a integridade do ZIP com `Get-FileHash`.

1. Abra `FreeRGB.exe`. No repositório, use `FreeRGB.cmd` ou `target\release\FreeRGB.exe` após compilar.
2. Autorize a solicitação de administrador para permitir o acesso aos controladores que exigem esse privilégio.
3. Aguarde a detecção automática. A lista mostra apenas os dispositivos compatíveis reconhecidos neste computador.
4. Escolha um perfil e ajuste o efeito e o brilho. Abra um cartão para configurar o dispositivo ou seus canais.
5. Em **Configurações**, revise os canais habilitados e use **Testar luzes** para identificar as saídas.
6. Para controlar velocidades, abra **Resfriamento**, confira sensores e canais e use **Aplicar e ativar**. Na primeira execução, as velocidades atuais são preservadas até a ativação.

Fechar a janela mantém o FreeRGB na bandeja. Para encerrar o aplicativo e solicitar a restauração do controle térmico, use **Sair e restaurar ventoinhas** no menu da bandeja.

### Atualizações automáticas

Ao iniciar e a cada 30 minutos, o FreeRGB consulta a última release estável (`latest`) do repositório público. Se houver uma versão SemVer superior com o ZIP Windows x64 e seu checksum, o botão **Atualizar para v…** aparece no topo da janela. Sem atualização disponível, o botão permanece oculto. Falhas de conexão não interrompem o aplicativo; a situação aparece em **Configurações → Atualizações** e a consulta será repetida automaticamente.

Clique no botão para baixar, verificar o SHA-256, instalar e reiniciar automaticamente. O aplicativo confere a versão do executável, restaura o controle das ventoinhas e encerra o supervisor antes de substituir `FreeRGB.exe` e `PawnIOLib.dll`. Perfis, preferências, `FreeRGB-data` e a configuração de inicialização do Windows são preservados porque a pasta e o caminho do executável continuam os mesmos. A pasta precisa permitir gravação e o PowerShell do Windows deve estar disponível.

Se a substituição falhar, o atualizador tenta restaurar os dois arquivos anteriores, reinicia a versão antiga e apresenta o erro. Os detalhes ficam em `update-error.log`; o backup permanece na pasta `.freergb-update-*` para recuperação. Uma falha na restauração das ventoinhas cancela a atualização e mantém o aplicativo aberto. O checksum verifica a integridade do download; a distribuição é obtida por HTTPS da release oficial. Nenhuma credencial GitHub é necessária para consultar releases públicas.

## Requisitos

| Requisito | Finalidade |
| --- | --- |
| Windows x64 | Plataforma do aplicativo |
| Microsoft Edge WebView2 Runtime | Execução da interface incorporada |
| Acesso de administrador | Acesso aos controladores e configuração do início automático |
| Driver PawnIO | Integrações que usam acesso de baixo nível, incluindo SMBus e determinados sensores térmicos |

O PawnIO é instalado separadamente. Quando a distribuição incluir `PawnIOLib.dll`, mantenha a biblioteca ao lado do executável ao mover o aplicativo.

O uso do aplicativo compilado dispensa Rust, Python e Node.js. O FreeRGB se comunica diretamente com as integrações suportadas e não exige aplicativos de controle RGB de terceiros.

## Compatibilidade e limites

**O FreeRGB não oferece suporte universal a hardware RGB ou controle de ventoinhas.** Cada função depende de uma integração compatível com o controlador e seu protocolo. Dispositivos expostos pela Iluminação Dinâmica do Windows também podem aparecer na lista.

- A detecção apresenta os nomes e canais reconhecidos no computador em uso. Alguns controladores podem aparecer com um nome genérico.
- Iluminação, sensores, velocidade e botões têm suporte independente: reconhecer uma dessas funções não garante as demais.
- LEDs ligados ao mesmo canal físico compartilham o efeito. Ventoinhas em um divisor PWM compartilham o controle de velocidade.
- Apagar a iluminação e desativar o controle são ações diferentes. Ao deixar de transmitir, o hardware pode manter a última cor ou retornar ao próprio modo.
- Os perfis de iluminação ficam no aplicativo; não são gravados no firmware dos dispositivos.
- O teste de iluminação verifica cores e saídas. O teste de identificação de ventoinhas altera temporariamente a velocidade e precisa ser iniciado pelo usuário.

## Seus ajustes

Perfis RGB, atalhos e preferências de aparência são salvos localmente pelo aplicativo. Os ajustes térmicos e os registros de recuperação ficam na pasta `FreeRGB-data`, ao lado do executável.

Use **Perfis → Exportar perfis** para salvar um backup da iluminação. A importação acrescenta os perfis com nomes únicos e preserva os atalhos e vínculos atuais. Esse arquivo não substitui um backup das configurações térmicas nem das associações locais de botões HID.

## Desenvolvimento

O desenvolvimento acontece na branch `develop`. A `main` contém o código destinado à publicação: cada atualização nela executa os testes, compila o aplicativo Windows x64 e publica uma release com tag `vMAJOR.MINOR.PATCH`, ZIP portátil e checksum SHA-256. A versão atual é `0.4.1`.

### Publicar uma versão

1. Trabalhe e integre as alterações na `develop`.
2. Antes de publicar, atualize a versão na `develop`: `python tools/release.py set 0.4.2` (substitua pela versão desejada). O comando sincroniza `Cargo.toml`, `Cargo.lock` e `app.manifest`; o Tauri herda a versão do Cargo.
3. Faça commit dos arquivos e abra um pull request de `develop` para `main`. Aguarde o check `windows` e revise as alterações.
4. Ao integrar o pull request, o workflow `Validate and release` publica o commit exato recebido na `main`. Não é necessário criar a tag ou a release manualmente.
5. Sincronize a `develop` com a `main` após a publicação, especialmente se o merge tiver usado squash.

Use **PATCH** para correções compatíveis, **MINOR** para funcionalidades compatíveis e **MAJOR** para mudanças incompatíveis. Nesta integração são publicadas versões estáveis `MAJOR.MINOR.PATCH`, sem sufixos de pré-release. A versão deve superar todas as tags estáveis existentes; versões repetidas ou divergentes impedem a publicação. Antes de `1.0.0`, a API ainda está em desenvolvimento e pode mudar entre versões menores.

O workflow valida pushes e pull requests em `develop` e `main`, mas publica somente a `main`. O acionamento manual também publica somente quando selecionada a `main`. Não envie alterações intermediárias à `main`: cada push nela representa uma publicação.

A release é preparada como rascunho com os downloads e só então tornada pública. Se houver falha antes da publicação, confira o rascunho e a tag no GitHub antes de reexecutar; uma tag existente nunca é sobrescrita automaticamente. Releases públicas devem ser corrigidas com uma nova versão.

O workflow usa o `GITHUB_TOKEN` do GitHub Actions com escrita limitada ao job de publicação, dispensando token pessoal. Configure no GitHub regras de proteção para `main` exigindo pull request e o check `windows`, e restrinja pushes diretos e alterações nas tags `v*`. Essas proteções são configurações do repositório, não são aplicadas pelos arquivos locais. Consulte [os gatilhos do GitHub Actions](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow) e [a criação de releases pelo GitHub CLI](https://cli.github.com/manual/gh_release_create).

Para compilar, prepare um ambiente **Windows x64** com Rust estável MSVC, ferramentas C++ do Visual Studio, Windows SDK e WebView2.

```powershell
.\build.cmd --release --locked
```

O executável será gerado em `target\release\FreeRGB.exe`. O script usa o toolchain de `.deps` quando disponível; caso contrário, utiliza o Cargo do `PATH`.

### Verificação

Com Cargo, Node.js e Python disponíveis no ambiente:

```powershell
cargo test --locked
python tools/test-release.py
node --test tools/test-frame-loop.cjs tools/test-discovery.cjs tools/test-model.cjs tools/test-cooling.cjs tools/test-theme.cjs tools/test-microphone-safety.cjs tools/test-updater.cjs
python tools/check-manifest.py
python tools/test-updater.py
```

Os testes cobrem descoberta, perfis, temas, curvas térmicas, relatórios HID, segurança das ações de áudio e atualização. A verificação do manifesto e os testes de atualização exigem o executável release compilado. Os testes do atualizador usam downloads simulados e instalações temporárias, sem atualizar a instalação em uso.

Para verificar a interface e a comunicação com Rust, compile a versão de desenvolvimento e execute:

```powershell
.\build.cmd --locked
.\target\debug\FreeRGB.exe --autoteste
```

O resultado fica em `autoteste.log`. Esse modo bloqueia comandos físicos de iluminação, resfriamento e áudio e usa simulação para o painel térmico; não substitui a validação em hardware.

## Licença

Distribuído sob a licença [Apache 2.0](LICENSE).
