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

1. Abra `FreeRGB.exe`. No repositório, use `FreeRGB.cmd` ou `target\release\FreeRGB.exe` após compilar.
2. Autorize a solicitação de administrador para permitir o acesso aos controladores que exigem esse privilégio.
3. Aguarde a detecção automática. A lista mostra apenas os dispositivos compatíveis reconhecidos neste computador.
4. Escolha um perfil e ajuste o efeito e o brilho. Abra um cartão para configurar o dispositivo ou seus canais.
5. Em **Configurações**, revise os canais habilitados e use **Testar luzes** para identificar as saídas.
6. Para controlar velocidades, abra **Resfriamento**, confira sensores e canais e use **Aplicar e ativar**. Na primeira execução, as velocidades atuais são preservadas até a ativação.

Fechar a janela mantém o FreeRGB na bandeja. Para encerrar o aplicativo e solicitar a restauração do controle térmico, use **Sair e restaurar ventoinhas** no menu da bandeja.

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

Para compilar, prepare um ambiente **Windows x64** com Rust estável MSVC, ferramentas C++ do Visual Studio, Windows SDK e WebView2.

```powershell
.\build.cmd --release --locked
```

O executável será gerado em `target\release\FreeRGB.exe`. O script usa o toolchain de `.deps` quando disponível; caso contrário, utiliza o Cargo do `PATH`.

### Verificação

Com Cargo, Node.js e Python disponíveis no ambiente:

```powershell
cargo test --locked
node --test tools/test-discovery.cjs tools/test-model.cjs tools/test-cooling.cjs tools/test-theme.cjs tools/test-microphone-safety.cjs
python tools/check-manifest.py
```

Os testes cobrem descoberta, perfis, temas, curvas térmicas, relatórios HID e segurança das ações de áudio. A verificação do manifesto exige o executável release compilado.

Para verificar a interface e a comunicação com Rust, compile a versão de desenvolvimento e execute:

```powershell
.\build.cmd --locked
.\target\debug\FreeRGB.exe --autoteste
```

O resultado fica em `autoteste.log`. Esse modo bloqueia comandos físicos de iluminação, resfriamento e áudio e usa simulação para o painel térmico; não substitui a validação em hardware.

## Licença

Distribuído sob a licença [Apache 2.0](LICENSE).
