# Botões Corsair

O botão com o boneco no K95 RGB Platinum e o botão abaixo da roda do Dark Core RGB Pro SE acionam o próximo perfil global. A atribuição acompanha o controle de iluminação do respectivo periférico. Desativar o vínculo RGB encerra sua captura; enviar uma paleta preta continua sendo controle de iluminação.

A sequência segue a lista de perfis e volta ao primeiro após o último. Uma pressão avança uma vez, mesmo se outro botão estiver pressionado. Soltar e manter pressionado não avançam novamente. O aplicativo pode permanecer minimizado. A interface ignora eventos durante edição, teste de luzes e redetecção, ou quando o dispositivo de origem já não tem um vínculo ativo.

No K95, o botão de iluminação aumenta o brilho global do perfil ativo em dez pontos percentuais por pressão. Ao ultrapassar 100%, volta a 0%. Um valor inicial de 85% passa para 95% e depois para 0%; de 0% em diante, a sequência é 10%, 20%, até 100% e 0% novamente. Segurar o botão não repete o incremento. Essa ação também funciona durante a edição, preservando o objeto que está sendo editado.

O botão de tranca alterna o bloqueio das teclas Windows esquerda e direita do K95. O bloqueio é executado no roteamento HID deste teclado, sem afetar outros teclados ou alterar o registro do Windows. O LED do botão de tranca usa verde para liberado e vermelho para bloqueado por padrão, com cores configuráveis por perfil no editor do K95. O indicador tem brilho próprio. Trocar de perfil ou redetectar a mesma interface mantém a trava. Encerrar o controle, desconectar a interface ou sair libera o roteamento das teclas Windows antes de restaurar o modo de hardware.

## Entrada e integração

- `src/profile_buttons.rs` seleciona a coleção de entrada pelo VID/PID, usage page, usage e número de série do controlador. Uma correspondência ambígua não é aberta.
- O K95 usa a coleção `FFC0:2`, cujo descritor no computador do usuário informa relatório de entrada `03` de 64 bytes. Ela é separada da coleção de iluminação `FFC2:4` e da coleção de respostas a comandos `FFC2:3` (relatório `0E`). Os controles de perfil, iluminação e tranca, índices de entrada 70, 71 e 96, recebem o modo `C0`, que combina HID padrão (`80`) com notificação Corsair (`40`). As demais teclas recebem HID padrão. Quando a trava está ativa, somente os índices 61 e 68 deixam de enviar HID; AltGr e as teclas internacionais permanecem habilitados. Os endereços dos LEDs são diferentes: perfil `7D`, iluminação `89` e tranca `08`.
- Os eventos NXP do teclado têm identificador `03` e mapa de bits. O índice 70 fica no byte 9, máscara `40`, contando o identificador como byte zero.
- O Dark Core e o receptor usam a coleção de notificações `FF42:2`, separada de `FF42:1`, usada pelos comandos. No Windows, a coleção do receptor fica na interface 3. A interface USB direta é 2. A seleção usa a coleção, e não presume que a numeração Linux e Windows seja igual.
- A notificação Bragi de botões tem tipo `02`; a máscara do botão de perfil é `80` no byte 2. USB direto e receptor têm validação própria de cabeçalho. Notificações de teclado, bateria e respostas de comandos não alteram o estado do botão do mouse.
- Um trabalhador nativo consulta as interfaces a cada 20 ms, sem leitura bloqueante e com limite de relatórios por passagem. Usa o mesmo mutex que protege os controladores, liberando-o antes de entrar no WebView. Falhas de abertura/leitura têm nova tentativa após dois segundos.
- O leitor descarta eventos já enfileirados ao abrir a sessão e registra o estado encontrado. Ao encerrar o controle, fecha o handle e limpa o estado da pressão. A interface confere novamente o vínculo antes de executar a ação.
- `window.freeRGBProfileButton` reutiliza `run(0)` e `choose()`, preservando o armazenamento e a aplicação existentes dos perfis.

Em **Botões e atalhos**, o estado da captura e o contador de pressões ajudam a verificar o funcionamento. Uma falha na captura não desativa a iluminação nem a entrada normal.

## Verificação

Os testes Rust cobrem cabeçalhos inválidos, outros botões pressionados junto com o de perfil, pressão/soltura/repetição, estado inicial de reconexão e preservação do roteamento HID de todas as teclas. O autoteste do aplicativo simula teclado e mouse percorrendo a mesma lista global, retorno ao primeiro perfil, desativação de um vínculo, edição e redetecção.

Para iluminação e tranca, os testes também cobrem os três bits de controle independentes, eventos enfileirados na abertura, ausência de repetição ao segurar, preservação de AltGr/ABNT2, liberação de Windows antes de sair do modo de software, cor somente no LED da tranca, limites do brilho e persistência das cores na importação/exportação. O autoteste bloqueia o comando físico de trava e usa um transporte simulado para validar a interface.

O diagnóstico das interfaces foi executado no computador do usuário. O usuário confirmou a troca de perfil pelos botões físicos do mouse e do teclado por USB, incluindo o teste de manter pressionado sem repetir. Após a correção da coleção do K95, o diagnóstico também registrou seis pressões e doze relatórios válidos de pressão/soltura, sem erro de leitura. O caminho Slipstream tem cobertura do parser e associação da interface conferida; a troca pelo botão via rádio ainda não foi validada fisicamente.

Em 27/12/2026, o usuário confirmou no K95 que os botões de iluminação e tranca funcionam: o brilho aumenta em 10% e volta a zero, e o botão de tranca alterna o indicador verde/vermelho e impede/libera a tecla Windows. Os 59 testes Rust, os 32 testes JavaScript, o autoteste da interface e a compilação release passaram.

Para repetir a consulta de interfaces, execute `FreeRGB.exe --profile-buttons-diagnostics`. O resultado fica em `profile-buttons-diagnostics.json`; esse comando não entra em modo de software nem envia cores. Com `--profile-buttons-validation`, o aplicativo abre o painel de botões e grava `profile-buttons-validation.json` com disponibilidade, erros e contadores. Não grava teclas digitadas, movimento do mouse ou relatórios brutos.

## Referências do protocolo

As referências foram usadas para identificar constantes e formatos de protocolo. O leitor e sua integração foram implementados em Rust no FreeRGB.

- [Mapa de entrada NXP e interpretação de relatórios do ckb-next](https://github.com/ckb-next/ckb-next/blob/master/src/daemon/keymap.c).
- [Modos de roteamento de entrada do ckb-next](https://github.com/ckb-next/ckb-next/blob/master/src/daemon/device.h).
- [Referência do Dark Core RGB Pro SE USB no OpenLinkHub](https://github.com/jurkovic-nikola/OpenLinkHub/blob/main/src/devices/darkcorergbproseWU/darkcorergbproseWU.go).
- [Notificações Slipstream no OpenLinkHub](https://github.com/jurkovic-nikola/OpenLinkHub/blob/main/src/devices/slipstream/slipstream.go).
