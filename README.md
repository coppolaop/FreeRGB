# FreeRGB

Aplicativo desktop para Windows x64 com Tauri 2, Rust e interface local em HTML, CSS e JavaScript. O executável contém a interface. O aplicativo usa WebView2, HID e as APIs do Windows. Não exige OpenRGB, iCUE, Python, Node.js, navegador aberto ou servidor local.

## Primeira execução

1. Abra `target\release\FreeRGB.exe` ou `FreeRGB.cmd`. A versão release solicita a permissão de administrador necessária ao driver ao iniciar. O lançador prefere a versão release e tenta compilar uma versão de desenvolvimento se não houver executável.
2. Escolha o perfil, o efeito e o brilho. A visão geral mostra somente os controladores RGB reconhecidos neste computador. As ilustrações representam tipos de dispositivo.
3. A detecção começa automaticamente ao abrir. Em **Configurações**, confira as saídas e o diagnóstico. Os vínculos salvos são retomados assim que a detecção termina.
4. Use o cartão do dispositivo para ligar ou desligar sua iluminação. No editor, escolha Todo o dispositivo ou um canal específico. Os canais também podem ser habilitados individualmente em Configurações.
5. Para apagar os LEDs, desligue a iluminação do dispositivo. Para parar de transmitir, desative seus canais em Configurações. Ao sair, o dispositivo pode manter a última cor. O aplicativo não grava perfis no firmware.

### Detecção automática

O aplicativo detecta os controladores ao abrir e verifica mudanças nas interfaces HID a cada cinco segundos. O receptor sem fio é consultado a cada trinta segundos para identificar dispositivos que acordaram ou desligaram sem reconectar o USB. A detecção completa só se repete quando houver mudança, falha de comunicação ou ausência de controladores. Uma falha tem nova tentativa após quinze segundos. A detecção parcial também é repetida se um módulo falhar, mesmo quando os dispositivos USB foram encontrados. Falhas de um módulo ou barramento não descartam os demais controladores identificados. Sem dispositivos, o intervalo é de trinta segundos.

Os perfis ficam preservados. As atualizações aguardam o fim de testes e diálogos de edição. Dispositivos com controle habilitado voltam ao efeito do perfil ativo automaticamente. Os canais principais de dispositivos reconhecidos passam a seguir o perfil ativo automaticamente. Rotas alternativas permanecem desativadas por padrão. Desativações explícitas registradas pelo usuário são preservadas.

### Inventário e perfis

A interface recebe nomes, tipos, identificadores e canais dos controladores detectados. Não existe uma lista fixa de componentes na visão geral. Em outro computador, aparecem apenas os dispositivos compatíveis reconhecidos nesse computador. Um H115i aparece como um dispositivo com canais de bomba e ventoinhas. A RAM é agrupada por controlador e barramento, com a quantidade de módulos detectada. Os canais RGB/ARGB da placa-mãe ficam no cartão da placa.

Um dispositivo desconectado desaparece da lista, mas seus ajustes ficam salvos por identificador. Ao reconectar ou trocar a ordem da detecção, os efeitos continuam associados ao dispositivo correto. Dispositivos de Iluminação Dinâmica usam o identificador fornecido pelo Windows. Modelos sem controlador compatível não são apresentados como controláveis.

Perfis antigos de dez grupos são migrados automaticamente, preservando vínculos habilitados, efeitos, brilho e atalhos. Uma cópia do formato anterior é mantida em freeRGBBackupV1 no armazenamento local do aplicativo. A correção de canais que ficaram sem configuração na versão seguinte recebe uma cópia em freeRGBBackupV2. Cada canal passa a registrar se sua ativação veio do padrão, de um vínculo antigo ou de uma escolha explícita do usuário. A importação aceita arquivos antigos e novos. Exportações novas incluem ajustes por dispositivo e canal, sem depender da ordem de detecção.

### Teste manual

Em **Configurações → Testar luzes**, selecione uma saída ou todas. Não é preciso habilitar previamente o controle. Escolha uma cor para mantê-la até parar ou pressione **Iniciar sequência** para quatro etapas de quatro segundos cada (vermelho, verde, azul e violeta). Pressione **Parar** ou feche o diálogo para encerrar. A sequência usa brilho moderado próprio, mesmo quando o perfil está apagado. O teste não altera o perfil salvo.

O perfil volta a controlar as saídas vinculadas. Saídas sem vínculo podem manter a última cor. Ao interromper o controle do mouse ou headset, o FreeRGB solicita a volta ao modo de hardware. O H115i agrupa os LEDs da bomba e do radiador. Testar uma parte pode apagar a outra se ela estiver sem vínculo.

### Cobertura

Validação visual mais recente informada pelo usuário em 26/12/2026: todos os dispositivos RGB estão funcionando, incluindo GPU e RAM. As quatro ventoinhas da placa-mãe aparentam compartilhar um canal de iluminação. A iluminação da bomba está fisicamente defeituosa. O agrupamento ARGB não determina o agrupamento dos cabos PWM de velocidade.

## Resfriamento inteligente

Abra **Resfriamento** para consultar temperaturas e RPM. A primeira execução preserva as velocidades atuais. **Aplicar e ativar** inicia o perfil equilibrado e salva os ajustes. O motor funciona no Rust, independente da janela. Fechar a janela mantém o aplicativo na bandeja. Para encerrar, use **Sair e restaurar ventoinhas** no menu da bandeja.

Cada canal permite escolher automático/original do hardware, perfil equilibrado, curva personalizada ou velocidade fixa, conforme as capacidades detectadas. O seletor apresenta todos os sensores nativos disponíveis, com a escolha recomendada primeiro. É possível nomear os grupos. As curvas aceitam de dois a sete pontos crescentes no formato `temperatura:porcentagem`, com limites conservadores de 30% a 100%, além dos limites do driver. A proteção térmica prevalece sobre velocidades baixas. Zero RPM da GPU continua sob responsabilidade do firmware no modo automático.

Por padrão, o H115i segue a temperatura do líquido com curva executada no próprio cooler. O gabinete segue a maior demanda entre curvas de CPU e GPU. A placa de vídeo segue sua própria temperatura, preservando o automático do firmware em baixa temperatura e usando uma faixa de histerese para evitar alternância frequente. Ao selecionar outro sensor para o H115i, o FreeRGB acompanha a curva em software. Os modos silencioso, equilibrado e extremo da bomba ficam disponíveis, sem oferecer parada. Uma alteração do cooler envia as configurações das duas ventoinhas juntas, com curva local segura para canais sem controle personalizado.

Em **Identificar ventoinhas**, o usuário inicia um teste de doze segundos, dividido entre 70% e 90%. **Interromper e restaurar** cancela o teste. A proteção pode elevar a velocidade. Nenhum teste físico começa automaticamente. As configurações anteriores voltam após o teste, ou o controlador assume seu modo seguro. Ventoinhas em um divisor PWM compartilham o canal, mesmo com nomes ou LEDs separados.

A descoberta térmica reconhece B450 AORUS M com IT8686E, H115i RGB Platinum e MSI RTX 4070 Gaming X Trio PCI 10DE:2786 / 1462:5136. A leitura local identificou três conectores de ventilação da placa-mãe, dois canais de controle NVIDIA, duas ventoinhas e a bomba do H115i, além de sensores de CPU, GPU, placa-mãe e líquido. Isso confirma telemetria e capacidades anunciadas. A resposta física a comandos de velocidade permanece para validação pelo usuário no app.

Antes de assumir um canal, o motor salva um registro de recuperação e inicia outro processo do próprio FreeRGB como supervisor. Se o motor parar ou deixar de responder, o supervisor tenta recuperar os canais. A GPU volta ao automático. A placa-mãe recupera os registros originais de controle automático. Se o estado original era apenas uma porcentagem manual, o fallback usa 100% para não manter uma velocidade baixa sem sensor. O H115i recebe uma curva local equilibrada. Falhas são apresentadas no painel; conflito detectado interrompe o controle do canal até reaplicar os ajustes. A recuperação não pode garantir sucesso se o driver, USB ou hardware não aceitar mais comandos.

A opção **Iniciar com o Windows** registra uma tarefa para a conta atual, com privilégios elevados e início na bandeja após entrar no Windows. A tarefa é reversível pelo app. Ajustes térmicos e recuperação ficam em `FreeRGB-data` ao lado do executável. Na instalação portátil deste computador, ficam em D. RGB e atalhos continuam com seu armazenamento anterior.

| Componente | Integração |
| --- | --- |
| Corsair K95 RGB Platinum ABNT2 (1B1C:1B2D) | RGB, digitação ABNT2 e botões de perfil confirmados. Botões de brilho em 10% e trava de Windows com indicador verde/vermelho confirmados em teste físico |
| H115i RGB Platinum (1B1C:0C17) | Canal de iluminação da bomba no cartão do H115i |
| 2 × ML140 PRO RGB ligadas ao H115i | Canal RGB das ventoinhas no cartão do H115i |
| Dark Core RGB Pro SE (1B1C:1B7E) | Slipstream 0A3E com respostas positivas aos quatro comandos de cor. USB direto experimental |
| Virtuoso RGB Wireless SE (1B1C:0A3D) | USB direto e Slipstream 0A3E. Indicador com cores configuráveis. Botão e indicador confirmados via Slipstream durante gravação, preservando o mute no início e no fim da captura. USB direto ainda aguarda essa validação |
| RTX 4070 Gaming X Trio (10DE:2786, 1462:5136) | Identificação exata por PCI e controle por NVAPI I2C, porta 1. Removida a exigência de leitura de cores, que este controlador não oferece. Envio inclui brilho. Aguarda teste visual manual |
| B450 AORUS M e quatro RS120 nos conectores ARGB da placa-mãe | Controle conjunto confirmado. Agora oferece tudo junto, ARGB 1, ARGB 2 e LEDs da placa/RGB. A separação dos conectores aguarda teste manual |
| 4 × Vengeance RGB Pro DDR4 CMW32GX4M4C3000C15 | Quatro módulos identificados com CRC válido. Envio revisado com modo direto para protocolo 4 ou superior, incluindo CRC e alternativa por palavras. Firmware antigo recebe efeito e buffer de cores. Aguarda novo teste manual |

Dispositivos expostos pela Iluminação Dinâmica do Windows (LampArray) aparecem com o nome informado pelo Windows e têm seus próprios controles. Nenhuma saída LampArray apareceu na máquina de teste. Um canal compartilhado recebe um único efeito. As duas saídas do H115i compartilham a transmissão. Ao vincular somente uma, os LEDs da outra recebem preto. O protocolo pressupõe quatro LEDs por ML140 e 16 na bomba. Não há comandos de rotação ou de configuração de refrigeração.

O reconhecimento de um HID confirma o identificador e a interface. No K95, o FreeRGB ativa o modo de software necessário para receber as cores, configura o brilho e envia a iluminação e habilita entrada HID padrão para todos os 152 identificadores de teclas, sem excluir teclas internacionais por uma tabela ANSI/ISO. Com a trava de Windows ativa, somente as duas teclas Windows ficam bloqueadas. Essa configuração encaminha eventos nativos ao Windows; não traduz caracteres nem altera o layout do sistema. O layout escolhido no Windows, incluindo ABNT2, deve ser preservado. Ao remover o vínculo, fechar o teste sem vínculo ou encerrar o app, o FreeRGB libera as teclas Windows e solicita a restauração do modo de hardware. A configuração é volátil e não grava macros ou perfis no firmware. A iluminação e a digitação ABNT2 funcionando juntas foram confirmadas em teste físico pelo usuário. As redetecções USB preservam a sessão de iluminação do K95 enquanto o caminho da interface permanece igual, evitando restaurar o perfil de fábrica durante a busca por outros dispositivos.

### Driver para RAM e placa-mãe

O suporte SMBus depende do driver oficial assinado [PawnIO](https://pawnio.eu/), uma instalação separada no Windows. O app continua independente do OpenRGB e do iCUE. A biblioteca PawnIOLib.dll é distribuída ao lado do executável e o módulo oficial AMD SmbusPIIX4 0.2.12 está incorporado. Mantenha a DLL ao mover o executável.

A instalação do driver exige autorização do usuário e administrador. Neste computador, o PawnIO oficial 2.2.0 foi instalado com autorização explícita. A versão release pede administrador automaticamente para acesso à RAM e à placa-mãe. Confirme a solicitação do Windows ao iniciar. A descoberta consulta buffers de identificação e retoma automaticamente os vínculos salvos.

O instalador oficial PawnIO não oferece uma opção de pasta. Seus arquivos ficam em Program Files e no local de driver definido pelo Windows. O aplicativo portátil FreeRGB e a biblioteca podem ficar no disco D. Essa dependência de sistema é separada da localização do app.

Os módulos reconhecidos ficam no cartão de memória, com um canal próprio para cada módulo. O envio direto distribui a paleta entre dez LEDs por módulo. Na B450 AORUS M, a saída RGB + ARGB continua controlando o conjunto. As saídas ARGB 1 e ARGB 2 usam inicialmente os setores 7 e 8 do mapa genérico, ainda sem confirmação específica dos conectores desta placa. A saída LEDs da placa e RGB controla os outros setores. Se os canais conjunto e individual estiverem habilitados, o individual tem prioridade. As configurações antigas permanecem válidas.

Use Testar luzes para identificar cada conector sem precisar conferir os cabos. Ventoinhas que compartilham um canal continuam com o mesmo efeito. As transferências do controlador são feitas em pares de setores. O FreeRGB mantém o último estado enviado ao setor vizinho. No primeiro envio, um vizinho que ainda não foi configurado pelo aplicativo pode apagar. O firmware anterior à versão 4 usa o caminho de efeito e buffer de cores, cuja aparência depende do firmware.

## Perfis, efeitos e botões

O suporte nativo agora inclui K70 RGB MK.2, MK.2 SE e MK.2 Low Profile, além do Dark Core RGB Pro. Os novos modelos exigem habilitar seu canal de controle e ainda precisam de validação física. Em **Botões e atalhos**, a camada HID multimarcas permite associar botões laterais 4/5 e teclas extras F13–F24 a próximo perfil ou brilho +10%, por dispositivo e com ativação explícita. Consulte a [matriz de compatibilidade, limites e testes](docs/button-compatibility.md). Protocolos desconhecidos não recebem comandos de RGB, bloqueio ou mute por semelhança de nome.

### Iluminação e trava do K95

O botão de iluminação aumenta o brilho global do perfil ativo em dez pontos percentuais por pressão. Quando o próximo valor ultrapassa 100%, volta a 0%. Segurar o botão não repete a ação. O botão de tranca bloqueia ou libera as teclas Windows do K95, preservando AltGr e as demais teclas. A trava funciona no Rust, inclusive com a janela minimizada, e permanece ao trocar de perfil. Encerrar o controle libera as teclas Windows.

No cartão **K95 → Trava da tecla Windows**, personalize as cores do LED do botão de tranca: verde para Windows liberado e vermelho para bloqueado por padrão. As cores são salvas por perfil e preservadas ao importar/exportar. O indicador tem brilho próprio para continuar visível com o brilho global em zero. O editor também permite bloquear ou liberar Windows pela interface. É necessário manter o controle do canal do K95 habilitado.

### Indicador do microfone Virtuoso

Abra o cartão do **Virtuoso → Indicador do microfone** para escolher as cores de **Mutado** e **Desmutado**. O padrão é vermelho e verde. As escolhas ficam em cada perfil e acompanham exportação, importação e mudanças entre USB e Slipstream. Desative o indicador para apagar a luz da ponta.

Com o controle do canal do headset habilitado, o indicador apenas lê o mute do microfone Virtuoso no Windows e atualiza a luz. O botão físico tem um tratamento separado: identifica o periférico pelo PID e pelo canal do receptor, exige relatório completo de pressão e soltura e só então permite uma ação de áudio. Mensagens de mouse, bateria e captura não autorizam mute/desmute. Pressões longas, estado desconhecido, filas antigas, falhas de leitura e mudanças de entrada descartam a ação. Uma alteração já aplicada pelo Windows ou por outro programa é preservada. A leitura e a atualização da luz funcionam no Rust, inclusive com o aplicativo minimizado e com efeito estático. O indicador tem brilho próprio, independente dos efeitos e do brilho global. Desabilitar o controle do canal devolve o headset ao modo de hardware.

O FreeRGB só envia comandos de mute/desmute por uma pressão física validada do headset ou pelas ações explícitas de Botões e atalhos. Uma tecla já pressionada ao abrir o aplicativo ou alterar o vínculo precisa ser solta e pressionada novamente para executar a ação. Erros de leitura, redetecções, notificações de captura, mudanças de perfil e ajustes de cores nunca alteram o mute. O autoteste bloqueia escritas de áudio e usa estado simulado para os testes de regressão. Os testes do botão também reproduzem os relatórios reais de headset e mouse preservados em `tools/fixtures/virtuoso-slipstream-notifications.json`. O argumento `--microphone-input-trace` consulta por até três minutos a coleção de notificações do receptor e o estado de mute; grava `target/microphone-input-trace.json`, sem capturar áudio nem enviar comandos HID.

O indicador identifica uma única entrada de áudio ativa por Virtuoso ou CORSAIR Slipstream, consultando o nome da entrada, o nome da interface e a descrição do dispositivo. Isso inclui o nome Microfone do Headset (CORSAIR Slipstream Multi-Device Receiver) usado pelo Windows. Não exige que ela seja o microfone padrão e não seleciona automaticamente entradas virtuais ou webcams. Se a entrada estiver ausente ou ambígua, a luz fica apagada e o editor mostra o erro. Os atalhos de mute continuam usando a entrada padrão do Windows. Em 27/12/2026, o teste físico via Slipstream confirmou o botão durante a gravação e a preservação do mute ao iniciar e encerrar a captura. O argumento `--microphone-diagnostics` grava em `microphone-diagnostics.json` a entrada escolhida e o estado de mute, sem alterar áudio ou iluminação.

Redetecções preservam as sessões de iluminação USB e Slipstream quando a interface e o periférico continuam os mesmos. A resposta `0D/03` do Virtuoso ao abrir um canal de iluminação já aberto permite tentar o envio das cores, cuja confirmação continua obrigatória. Outras recusas e falhas de envio permanecem visíveis no diagnóstico. Uma falha de controle RGB não significa que o áudio do headset perdeu a conexão.

O aplicativo salva as configurações no armazenamento local do WebView2. O brilho individual multiplica o brilho global. Cada dispositivo pode seguir a iluminação global ou usar cor fixa, onda arco-íris, respiração, ciclo de cores ou piscar. A velocidade é compartilhada.

Em **Botões e atalhos**, atribua F1 a F12 ou clique em Executar. Os atalhos globais continuam com sua função original e ficam suspensos durante a edição em uma caixa de diálogo. O aplicativo usa a entrada e a saída multimídia padrão do Windows. Defina o Virtuoso como padrão para controlar o mute dele. Os botões dedicados de perfil do K95 RGB Platinum e do Dark Core RGB Pro SE recebem automaticamente a ação de próximo perfil global enquanto o FreeRGB controla a iluminação do respectivo periférico. A sequência segue a lista de perfis e retorna ao primeiro após o último. Segurar o botão não repete a troca. A troca de perfil também opera com o aplicativo minimizado e fica suspensa durante a edição e a redetecção. O painel mostra o estado da captura e o número de pressões recebidas. O K95 também oferece os controles de brilho e trava descritos acima. USB direto e Slipstream têm leitores próprios para os eventos do mouse; outros botões dedicados do mouse não são remapeados. Mantenha o aplicativo aberto durante o uso.

Detalhes da captura e dos comandos de diagnóstico dos botões Corsair estão em [Botões de perfil Corsair](docs/corsair-profile-buttons.md).

### Importar perfis da antiga interface web

O navegador antigo e o aplicativo usam armazenamentos separados. Se você salvou perfis na versão anterior, encerre o servidor antigo e execute `node tools/export-legacy.cjs` na raiz. Abra http://127.0.0.1:8765/ no mesmo perfil do navegador antigo e baixe o JSON. Esse utilitário opcional serve uma página local uma vez e encerra. Os dados ficam no navegador até o download.

Em **Perfis → Importar perfis**, escolha o JSON. Os perfis são acrescentados com nomes únicos. Os atalhos e vínculos atuais são preservados. Os vínculos da antiga API não são compatíveis. Use **Exportar perfis** para backups.

## Desenvolvimento

Requisitos para compilar no Windows x64: Rust estável MSVC, ferramentas C++ do Visual Studio, Windows SDK e WebView2. O lançador de compilação usa o Rust em `.deps` quando presente ou o toolchain do PATH.

```powershell
.\build.cmd --release --locked
```

Após compilar release, `python tools/check-manifest.py` verifica a permissão solicitada pelo executável sem executá-lo. Execute também `node --test tools/test-discovery.cjs tools/test-model.cjs tools/test-cooling.cjs tools/test-theme.cjs tools/test-microphone-safety.cjs` para validar descoberta, perfis, curvas e a separação entre o indicador e comandos de áudio. Com Cargo no PATH, use `cargo test --locked` para verificar relatórios HID, pacotes de resfriamento, curvas, isolamento de falhas e preservação do mute durante início/fim de gravações, notificações, falhas e reconexões simuladas. Execute `target\debug\FreeRGB.exe --autoteste` após `cargo build --locked` para testar a interface e a comunicação com o Rust, com resultado em `autoteste.log`. Esse modo bloqueia comandos físicos de iluminação, resfriamento e áudio, e usa transporte simulado no painel térmico.

O argumento `--diagnostico` grava `diagnostico.json` com interfaces e disponibilidade de áudio. `--thermal-diagnostics` grava `thermal-diagnostics.json` com temperaturas, RPM e capacidades, preservando as velocidades. A leitura usa o driver PawnIO e pede administrador. Não execute instâncias de diagnóstico durante outro teste USB. Os módulos oficiais LpcIO e AMDFamily17, incorporados ao executável, complementam o módulo SMBus e não exigem instalar outro driver.

### Referências técnicas

- [Tauri 2, comandos Rust](https://v2.tauri.app/develop/calling-rust/)
- [Microsoft LampArray](https://learn.microsoft.com/en-us/uwp/api/windows.devices.lights.lamparray)
- [Relatórios de iluminação de teclados Corsair, ckb-next](https://github.com/ckb-next/ckb-next/blob/master/src/daemon/led_keyboard.c)
- [Protocolo Hydro Platinum, liquidctl](https://github.com/liquidctl/liquidctl/blob/main/liquidctl/driver/hydro_platinum.py)
- [Receptor USB e canais de periféricos, OpenLinkHub](https://github.com/jurkovic-nikola/OpenLinkHub/blob/main/src/devices/headsetdongle/headsetdongle.go)
- [Dark Core Pro SE, OpenLinkHub](https://github.com/jurkovic-nikola/OpenLinkHub/blob/main/src/devices/darkcorergbproseW/darkcorergbproseW.go)
- [Virtuoso SE, OpenLinkHub](https://github.com/jurkovic-nikola/OpenLinkHub/blob/main/src/devices/virtuosoSEW/virtuosoSEW.go)
- [Identificação de GPUs MSI V2](https://github.com/CalcProgrammer1/OpenRGB/blob/master/Controllers/MSIGPUController/MSIGPUv2Controller/MSIGPUv2ControllerDetect.cpp)
- [Sequência de cor e ausência de leitura de cores MSI V2](https://github.com/CalcProgrammer1/OpenRGB/blob/master/Controllers/MSIGPUController/MSIGPUv2Controller/RGBController_MSIGPUv2.cpp)
- [Protocolo K95 e inicialização](https://github.com/CalcProgrammer1/OpenRGB/blob/master/Controllers/CorsairPeripheralController/CorsairPeripheralController.cpp)
- [Controlador Corsair DRAM](https://github.com/CalcProgrammer1/OpenRGB/blob/master/Controllers/CorsairDRAMController/CorsairDRAMController.cpp)
- [Módulos oficiais PawnIO](https://github.com/namazso/PawnIO.Modules)
- [RGB Fusion 2 SMBus e lista de placas](https://github.com/CalcProgrammer1/OpenRGB/blob/master/Controllers/GigabyteRGBFusion2SMBusController/GigabyteRGBFusion2SMBusControllerDetect.cpp)

## Aparência

Em **Configurações → Aparência**, escolha **Seguir o sistema**, **Claro** ou **Escuro**. O padrão segue o tema do sistema operacional e acompanha suas mudanças enquanto o aplicativo está aberto. A escolha fica salva neste computador, independentemente dos perfis de iluminação.
