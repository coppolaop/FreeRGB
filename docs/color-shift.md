# Transição entre duas cores

O efeito usa uma interpolação RGB linear por tempo: todos os componentes
avançam na mesma proporção e chegam juntos à segunda cor, retornando em seguida
à primeira. A duração independe da distância entre as cores e da quantidade de
quadros enviados. Alterar a velocidade preserva a posição atual da transição.

Referência de comportamento: Color Shift da Corsair. O guia oficial do CUE
(antecessor do iCUE), página impressa 9 / página 11 do PDF, documenta duas cores
alternadas e tempos aproximados de 7 s, 4 s e 1,5 s por transição. O catálogo
atual do iCUE continua listando Color Shift e Gradient separadamente.

- https://softwaredownloads.corsair.com/Files/Gaming-Keyboards/CUE-QSG.pdf#page=11
- https://www.corsair.com/us/en/explorer/diy-builder/fans/explaining-lighting-types-for-corsair-rgb-fans/

No FreeRGB, as posições 1, 50 e 100 do controle correspondem a 7 s, 4 s e
1,5 s por trecho. As posições intermediárias interpolam essas durações.
A interpolação RGB linear é uma aproximação própria: as fontes não publicam
a fórmula interna, a curva de interpolação ou a frequência de atualização do iCUE.

O ciclo tenta atualizar a cada 16 ms, descontando o tempo de processamento e
envio. Os envios permanecem sequenciais; a frequência física depende do hardware.

## Ciclo de cores

O ciclo segue o espectro em seis trechos contínuos: vermelho, amarelo, verde,
ciano, azul, magenta e vermelho novamente. Cada trecho usa a mesma escala de
duração acima. Assim, uma volta completa leva 42 s na velocidade 1, 24 s na
velocidade 50 e 9 s na velocidade 100. O controle preserva a cor atual ao mudar
a velocidade, e o ciclo usa a mesma atualização de 16 ms das duas cores.

A referência visual é o efeito Rainbow listado pela Corsair; a sequência HSV,
os tempos do ciclo e a frequência de atualização são escolhas do FreeRGB,
não especificações publicadas do iCUE.
