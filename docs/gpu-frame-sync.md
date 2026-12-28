# Sincronização da iluminação da GPU

O controlador MSI RTX 4070 Gaming X Trio usa ITE9 via NVAPI. Cada escrita
continua exigindo pelo menos 20 ms antes da próxima escrita na GPU.

## Envio de um quadro

1. Preparar a GPU em modo de programação, antes de transmitir aos demais
   componentes.
2. Ativar a cor da GPU com a escrita de modo estático.
3. Transmitir o mesmo quadro para USB, placa-mãe/RAM e Iluminação Dinâmica.
   Esse trabalho pode ocupar a pausa de 20 ms após a ativação da GPU.
4. Aguardar o restante dessa pausa, se ainda houver, antes de liberar o quadro.

O prazo é contado após o retorno de cada chamada NVAPI, inclusive em caso de
erro. A próxima escrita sempre aguarda esse prazo. Não há escritas concorrentes
na GPU, tarefas em segundo plano ou fila de quadros antigos.

## Escritas evitadas

A primeira configuração mantém as sete escritas anteriores, sem acesso ao
registro de gravação persistente 0x3F. Após uma configuração confirmada, o driver
reutiliza a configuração fixa e escreve apenas os componentes RGB alterados,
mantendo a entrada em modo de programação e a ativação final da cor.

Uma alteração passa a exigir três a cinco escritas (60 a 100 ms de intervalos),
em vez de sete (140 ms). A última pausa pode coincidir com outros transportes.
Uma cor idêntica não gera escrita. Qualquer falha invalida os valores guardados;
o próximo envio repete a configuração completa. Desabilitar o canal ou detectar
novamente os dispositivos também reinicia esse estado.

Os tempos acima são custos previstos das pausas, não medidas de latência visual.
O driver, o firmware e o envio sequencial nos demais controladores ainda podem
produzir diferenças de tempo. A sincronização física precisa ser conferida nos LEDs.

Testes usam transporte simulado para verificar as pausas reais de 20 ms, as
escritas parciais, a ativação somente após preparação e a recuperação de erros em
cada uma das sete escritas iniciais. Os testes não acionam o hardware.
