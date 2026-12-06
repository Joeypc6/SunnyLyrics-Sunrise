# Sunny Lyrics

O Sunny Lyrics mostra a letra da música que você está ouvindo, linha por linha no ritmo da música: no seu HUD e
flutuando no mundo ao seu redor.

## Primeiros passos

Toque uma música no Spotify, em um navegador ou em qualquer player que apareça nos controles de mídia do seu sistema. O
Sunny Lyrics o encontra sozinho. Não é preciso fazer login.

- **Windows:** funciona com tudo que aparece no painel de mídia (o pop-up do volume).
- **Kopuz:** o Sunny Lyrics conversa direto com o Kopuz e usa as letras dele (palavra por palavra quando existem), no
  Windows, Linux e macOS.
- **Linux:** precisa do comando `playerctl`.
- **macOS:** o Spotify e o Apple Music são detectados. Na primeira vez, o macOS pergunta se o Minecraft pode controlá-los;
  permita (Ajustes do Sistema > Privacidade e Segurança > Automação). Outros players não são detectados no macOS.

Se vários apps tocam ao mesmo tempo, **App de música** (aba Sincronia) escolhe qual seguir: Spotify, Kopuz ou o navegador. Aí só a música dele aparece, e nada enquanto ele não toca. **Detectar** (padrão) segue a música que o sistema diz estar tocando.

## De onde vêm as letras

1. **As letras do Kopuz,** quando a música toca no Kopuz.
2. **Seus próprios arquivos.** Coloque arquivos `.lrc` (sincronizados) ou `.txt` (simples) em
   `config/sunnylyrics/lyrics/`, com o nome `Artist - Title.lrc` ou `Title.lrc`. Os seus sempre vencem.
3. **LRCLIB.** Senão, a música é buscada em lrclib.net, um banco público e gratuito de letras. Só título, artista,
   álbum e duração são enviados.

O mod não traz letras e guarda as encontradas só na memória até você sair.

## Estilos

Escolha um visual com **Estilo** na página Configurações (aba Exibição):

- **Cena**: cada linha surge em algum lugar do mundo ao seu redor (sobre um animal ou jogador próximo, ou logo
  à frente), letra por letra em sua própria cor brilhante, com brilhos; depois some e a próxima aparece em outro lugar.
  **Cores da cena** escolhe uma cor nova a cada linha, sua cor de destaque ou as cores do álbum. Com **Mostrar letras** em No HUD ou Ambos, as letras também aparecem no
  HUD, com todas as configurações dele.
- **Vibrante**: as palavras se acendem em cores ensolaradas e fluidas conforme são cantadas, com um brilho suave, uma
  leve onda e a palavra atual saltando. No mundo, as palavras balançam e flutuam, e notas sobem ao redor delas.
- **Arco-íris**: cada letra de uma cor, percorrendo a linha.
- **Cores do álbum**: cores tiradas da capa da música (Windows).
- **Clássico** (padrão): cores simples, sem movimento. É o mais leve para o FPS: os outros estilos e a letra no mundo desenham mais texto a cada quadro.

**Fonte** (aba Exibição) define a fonte da letra, no HUD e no mundo: a do jogo, Neon, Neon cursiva, Arcade, Terminal, Pixel, Letreiro, Retrô, Manuscrita, Marcador ou Espacial; **Negrito** a engrossa. A prévia no fim da página de configurações mostra sua letra como ela vai ficar. Os dois gatos do painel mudam a cada vez (**Gatos: Gatos aleatórios**), ou escolha-os com **Escolher meus gatos**.

A aba **Estilos** tem looks prontos (Limpo, Neon, MÚSICA, Onda arco-íris, Karaokê, Pôr do sol, RETRÔ, Meia-noite, Sonhador, PÔSTER): um clique define estilo, fonte e cores de uma vez; cada bloco aparece no seu look.

### Onde ficam as linhas

**Posicionamento** (aba Mundo, ou o botão de posição do painel `;`) define onde ficam as linhas no mundo, uma linha
por vez:

- **À frente** (padrão): cada linha a uns 15 blocos à sua frente, alternando direita e esquerda, um pouco acima dos
  olhos, voltada para você. Fica parada enquanto você anda; acima de 7 blocos por segundo ela acompanha você (por
  completo a partir de 20), e as linhas novas saem mais longe e maiores. **Distância** e **Altura** a movem.
- **Céu**: cada linha no alto, num anel de 20 blocos à sua volta e 14 de altura, à frente, à direita e à esquerda por
  vez, inclinada para olhar para você.

As linhas aparecem através das paredes (**Ver através de paredes**, ligado por padrão). **Cores da letra** (aba Exibição, para Clássico e para Cena com sua cor de destaque): **Do ambiente** (padrão) tinge a letra conforme o que está ao seu redor, no HUD e no mundo: flamejante perto de fogo ou lava, roxa numa floresta distorcida ou perto de endermen, verde perto de zumbis ou em áreas verdes; onde nada tem cor, ela mantém sua cor de destaque. **Cores fixas** usa as cores de texto e destaque que você escolher. Configurações que não mudam nada com suas outras escolhas ficam ocultas. **Posição: HUD** as mostra na
sua tela.

## Layouts do HUD

Na aba HUD das Configurações, **Layout do HUD** muda como a letra fica na tela (Cena a mostra no mundo):

- **Faixa**: as linhas sobre um painel suave.
- **Cartão**: um cartão de vidro escuro com a música, suas cores, um pequeno equalizador, as linhas e uma barra de
  progresso. Ele fica quando a música não tem letra.
- **Compacto**: uma linha numa barra fina com uma linha de progresso.
- **Flutuante**: as linhas sem painel.

**Linhas exibidas** define 1, 3 ou 5 linhas. Enquanto uma música toca, um cartão com capa, nome, artista e tempo fica no topo esquerdo (aba Exibição: **Cartão da música**: Topo direito, Topo esquerdo ou Desligado; sem **Manter o cartão** ele só aparece por 5 segundos quando uma música começa).

Enquanto sua música toca, a música do Minecraft abaixa e volta depois (**Baixar música do Minecraft**). As letras somem
5 segundos depois de a música pausar ou parar (**Ocultar em pausa**).

Músicas de um navegador (YouTube e afins): o nome "Artist - Title (Official Video)" é separado e limpo, e um vídeo mais
longo que a música ainda acha sua letra; ajuste **Tempo das linhas** se o vídeo tiver introdução. O Sunny Lyrics não
consegue ler as legendas de uma página web: nenhum mod de Minecraft enxerga dentro do seu navegador.

## Teclas

- **'** (apóstrofo): mostrar ou ocultar as letras.
- **;**: abrir o painel de letras.
- **Faixa anterior**, **Tocar / pausar**, **Próxima faixa**: sem tecla até você escolher.

Mude em Opções > Controles > Sunny Lyrics.

## O painel de letras

- **Tocando agora**: a música, seu player e o tempo, com **◀◀**, **−10 s**, **▶ ❚❚**, **+10 s** e **▶▶** para o seu
  player de música.
- **Tempo das linhas**: se as linhas vêm cedo ou tarde, toque em **−50 −10 +10 +50** (ms) para esta música; **↺**
  redefine.
- **Tempo das palavras**: se o preenchimento palavra por palavra adianta ou atrasa em relação ao canto, use os mesmos
  botões. Este vale para todas as músicas (também está na página Configurações).
- **Recarregar arquivos**, **Limpar cache** e **Pasta de letras**.
- **Festas…**, **Configurações…**, **Ocultar letras** e **Concluir** na parte de baixo.

## Festas de audição

Compartilhe o que você ouve com todos no servidor. Toque em **Festas…** no painel de letras:

- A lista mostra ao vivo cada festa do servidor: o anfitrião, a música e quantos estão ouvindo.
- **Entrar** para ouvir junto, **Sair** para parar, **Encerrar** a sua, ou **Criar sua festa**. Várias festas podem
  rodar ao mesmo tempo, uma por anfitrião.
- **Como anfitrião** você escolhe a música: digite uma música em **Trocar música** e tecle Enter (o Kopuz, ou o Spotify
  se você toca Spotify e o conectou, toca o primeiro resultado), e use **◀◀ −10 s ▶ ❚❚ +10 s ▶▶**. Todos seguem seu
  player.
- **Compartilhar o controle**: sob seus controles, cada ouvinte tem **Co-anfitrião** (também pode trocar a música,
  pausar, pular e mover ±10 s no seu player) e **Tornar anfitrião** (passa a festa adiante; você continua nela como
  ouvinte).
- **Como membro** você vê a letra do anfitrião no mesmo instante. **Tocar em** escolhe como você ouve a música:
  **Desligado** (só letras, toque você mesmo), **Spotify** ou **Kopuz**. O Sunny Lyrics nunca envia música: seu próprio
  player a toca.
- Uma festa acaba quando o anfitrião a encerra ou sai do servidor. Ela exige o Sunny Lyrics no servidor (ou em um mundo
  single player aberto para LAN).

### Festas no Kopuz

Com **Tocar em: Kopuz**, o Sunny Lyrics acha a música do anfitrião no Kopuz (kopuz.moe, um player de música gratuito), a
inicia na posição do anfitrião, pausa e retoma com ele e a corrige se ela se desalinhar. Basta deixar o Kopuz aberto;
a música precisa estar na sua biblioteca do Kopuz ou em uma das fontes dele.

### Festas no Spotify

Com **Spotify Premium**, **Tocar em: Spotify** inicia cada música no **seu próprio Spotify** na posição do anfitrião.
É preciso um app Spotify seu (o Spotify só permite isso assim):

1. Entre em developer.spotify.com, abra o Dashboard e crie um app.
2. Adicione o URI de redirecionamento `http://127.0.0.1:43127/callback` e marque **Web API**.
3. Copie o **Client ID** do app.
4. Toque em **Configurar Spotify…** na página Festas: isso abre `config/sunnylyrics/`. Cole o id em `spotify.json`:
   `{"client_id": "your id"}`.
5. Toque em **Conectar Spotify** e entre no navegador. O Sunny Lyrics só pede para ler e controlar a reprodução.

- O Spotify precisa estar aberto em um dispositivo (este PC ou seu celular).
- Se você escolher outra música por conta própria, a festa deixa de conduzir: toque em **Voltar à festa** para retornar.
- Só um token de login é guardado, em `config/sunnylyrics/spotify-token.json`. **Desconectar Spotify** o apaga.

## Configurações

Todas as opções ficam na página **Configurações**: toque em **Configurações…** no painel de letras, ou em **Config** do
Sunny Lyrics na lista de mods. As cores têm **Escolher…**: arraste no quadrado e na barra de matiz, clique numa
predefinição ou digite um código hex, depois **Usar cor**. Abas:

- **Exibição**: onde as letras aparecem, o estilo, as cores, a sombra do texto, o cartão da música, a música do jogo e
  ocultar em pausa.
- **HUD**: o layout (Faixa, Cartão, Compacto, Flutuante), linhas exibidas, posição, tamanho, fundo e deslocamentos.
- **Mundo**: posicionamento, distância, altura, tamanho do texto, brilho, brilhos.
- **Sincronia**: tempo das linhas e das palavras para todas as músicas, busca online, seus arquivos `.lrc`, letra
  simples.
- **Festa**: qual player toca as músicas da festa.

Aponte para uma opção para ver o que ela faz. **‹ ›** mudam um número passo a passo, **« »** de dez em dez; **Redefinir
aba** devolve a aba aos valores padrão.
