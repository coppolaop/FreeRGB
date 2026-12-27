# Compatibilidade dos botões

O suporte é determinado pelo protocolo e pela coleção de entrada, e não pelo nome ou pela marca isoladamente. Implementação de protocolo e teste automatizado não equivalem a validação física em todos os modelos.

## Corsair nativo

| Modelo | VID:PID | Ações e indicador | Validação |
| --- | --- | --- | --- |
| K95 RGB Platinum | 1B1C:1B2D | Perfil, brilho +10%, trava Windows e cores do LED da trava | Confirmado pelo usuário |
| K70 RGB MK.2 | 1B1C:1B49 | Mesmas ações NXP e cores da trava | Protocolo documentado e testes; sem unidade física |
| K70 RGB MK.2 SE | 1B1C:1B6B | Mesmas ações NXP e cores da trava | Protocolo documentado e testes; sem unidade física |
| K70 RGB MK.2 Low Profile | 1B1C:1B55 | Mesmas ações NXP e cores da trava | Protocolo documentado e testes; sem unidade física |
| Dark Core RGB Pro SE | 1B1C:1B7E | Próximo perfil; USB e receptor Slipstream 0A3E | USB confirmado pelo usuário; rádio com testes do parser |
| Dark Core RGB Pro | 1B1C:1B80 | Próximo perfil; mesmo protocolo USB e Slipstream 0A3E | Protocolo documentado e testes; sem unidade física |
| Virtuoso RGB Wireless SE | 1B1C:0A3D | Mute físico validado e LED do microfone configurável | Slipstream confirmado pelo usuário durante gravação |

Os novos modelos começam com o canal de controle desativado. Habilite o canal em Configurações para assumir RGB e botões nativos. Perfis antigos do K95 e do Dark Core SE preservam seu comportamento. As cores da trava ficam no cartão de cada modelo e são preservadas na importação/exportação de perfis. K95 Platinum XT, K100, K70 PRO/CORE/TKL e K55 não recebem comandos NXP por semelhança de nome: usam protocolos diferentes.

A integração nativa de teclado controla uma unidade por vez. Se houver mais de um teclado da lista conectado, a seleção é considerada ambígua e nenhum recebe comandos nativos. As associações HID individuais continuam disponíveis. A seleção exige VID/PID exatos e coleção de iluminação FFC2:4/interface 1, além da coleção de entrada FFC0:2 única para aquele dispositivo. Não escolhe a primeira correspondência.

O receptor valida o seletor do mouse a partir do PID efetivamente identificado no canal. Dois mouses reconhecidos no mesmo receptor tornam a origem ambígua e desativam a captura nativa de perfil. Pacotes de outros canais, bateria e captura de áudio não são botões de perfil. Filas que não puderem ser drenadas não produzem ações. Mudanças de origem reinicializam a captura.

## HID padronizado de qualquer marca

Em **Botões e atalhos → Botões HID de outras marcas e modelos**, associe:

- Botões laterais 4 e 5 de mouses que os anunciam ao Windows.
- Teclas extras F13 a F24, inclusive teclas de macro que sejam expostas como essas teclas por firmware ou driver.
- Ações disponíveis: próximo perfil e brilho global +10%, voltando a zero após 100%.

Não há lista de marcas para esse caminho: dispositivos gamer Corsair, Logitech, Razer, SteelSeries, HyperX e de outras marcas são elegíveis **se enviarem esses eventos padronizados com identidade HID física**. Isso não implica suporte aos protocolos RGB, DPI, G-keys, perfil embarcado, mute ou LEDs proprietários de todos esses fabricantes. Headsets de outras famílias continuam com seu mute nativo; o FreeRGB não infere um comando de áudio a partir de pacotes desconhecidos.

As associações são locais ao computador, salvas junto aos atalhos, independentes do perfil e desativadas por padrão. Não são importadas de um arquivo de perfis. Cada associação usa o caminho completo da coleção física e sua classe, não o nome comercial nem um estado global de tecla. O painel mostra o último botão elegível detectado para identificar dispositivos com nomes iguais. Não registra caracteres digitados, movimento, roda, cliques principais, áudio ou relatórios brutos.

Após associar, reiniciar ou reconectar, pressione e solte uma vez para preparar o botão. As próximas pressões precisam formar um gesto completo de 15 ms a 2 s. Repetições não criam novas pressões. Uma ação é consumida uma única vez, expira em 250 ms e é cancelada se o vínculo ou a topologia mudar. Fontes nulas, virtuais sem caminho HID físico, desconhecidas ou ambíguas são descartadas. Nenhum atalho global é usado como substituto quando a origem não puder ser identificada. A função original do botão no Windows permanece ativa.

O caminho genérico não tem ações de mute, unmute, áudio ou bloqueio Windows e não envia comandos ao dispositivo. O caminho de mute do Virtuoso mantém sua autorização opaca de gesto e observação recente do endpoint; o observador do LED continua somente leitura. Iniciar/encerrar gravação não autoriza uma alteração de mute.

## Verificação

Os testes Rust cobrem o registro e a coleção exatos, origem e seletor, ausência de associações automáticas, pressão/soltura/repetição, botão já pressionado ao registrar, reconexão, ambiguidade, troca de associação, expiração e consumo único. A regressão do Virtuoso reproduz os pacotes reais do receptor e preserva mute durante captura. Os testes JavaScript verificam persistência, cores independentes, rejeição de ações/controles inválidos e a ausência de escritores de áudio na nova camada. O autoteste integrado exercita os editores das variantes Corsair, origens erradas, vínculos removidos, brilho e perfil, sem comandos físicos de áudio ou trava.

`FreeRGB.exe --standard-buttons-diagnostics` enumera as fontes elegíveis sem registrar um leitor de entrada ou enviar comandos, e grava o resultado em `target/standard-buttons-diagnostics.json`. Os caminhos desse diagnóstico identificam dispositivos locais e não devem ser publicados sem revisão.

## Referências de protocolo

- [PIDs, famílias NXP/Bragi e variantes no ckb-next](https://github.com/ckb-next/ckb-next/blob/master/src/daemon/usb.h).
- [Mapa de teclas e LEDs NXP no ckb-next](https://github.com/ckb-next/ckb-next/blob/master/src/daemon/keymap.c).
- [Coleções e detecção dos K70 MK.2 no OpenRGB](https://github.com/CalcProgrammer1/OpenRGB/blob/master/Controllers/CorsairPeripheralController/CorsairPeripheralControllerDetect.cpp).
- [Raw Input e origem por dispositivo no Windows](https://learn.microsoft.com/en-us/windows/win32/inputdev/using-raw-input).
- [Eventos padronizados de mouse no Windows](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-rawmouse).
