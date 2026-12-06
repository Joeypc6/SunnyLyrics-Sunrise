# Sunny Lyrics

Sunny Lyrics muestra la letra de la canción que escuchas, línea a línea al ritmo de la música: en tu HUD y flotando en el
mundo a tu alrededor.

## Primeros pasos

Reproduce una canción en Spotify, un navegador web o cualquier reproductor que aparezca en los controles multimedia de
tu sistema. Sunny Lyrics lo encuentra solo. No hace falta iniciar sesión.

- **Windows:** funciona con todo lo que sale en el panel multimedia (la ventana del volumen).
- **Kopuz:** Sunny Lyrics habla directamente con Kopuz y usa sus propias letras (palabra a palabra cuando las tiene), en
  Windows, Linux y macOS.
- **Linux:** necesita el comando `playerctl`.
- **macOS:** se detectan Spotify y Apple Music. La primera vez, macOS pregunta si Minecraft puede controlarlos; permítelo
  (Ajustes del Sistema > Privacidad y seguridad > Automatización). Otros reproductores no se detectan en macOS.

Si suenan varias apps a la vez, **App de música** (pestaña Sincro) elige a cuál seguir: Spotify, Kopuz o tu navegador. Entonces solo se muestra su canción, y nada mientras no suena. **Detectar** (por defecto) sigue la canción que tu sistema da como actual.

## De dónde salen las letras

1. **Las letras de Kopuz,** cuando la canción suena en Kopuz.
2. **Tus propios archivos.** Pon archivos `.lrc` (sincronizados) o `.txt` (simples) en `config/sunnylyrics/lyrics/`, con
   el nombre `Artist - Title.lrc` o `Title.lrc`. Los tuyos siempre ganan.
3. **LRCLIB.** Si no, la canción se busca en lrclib.net, una base de letras pública y gratuita. Solo se envían el
   título, el artista, el álbum y la duración.

El mod no incluye letras y las que encuentra solo las guarda en memoria hasta que sales.

## Estilos

Elige un aspecto con **Estilo** en la página Ajustes (pestaña Pantalla):

- **Escena**: cada línea aparece en algún lugar del mundo a tu alrededor (sobre un animal o jugador
  cercano, o justo delante), letra a letra con su propio color brillante y destellos; luego se desvanece y la siguiente
  surge en otro sitio. **Colores de escena** elige un color nuevo por línea, tu color de realce o los colores del álbum. Con **Mostrar letras** en En el HUD o Ambos, las
  letras también salen en el HUD, con todos sus ajustes.
- **Vibrante**: las palabras se iluminan con colores soleados y fluidos al cantarse, con un brillo suave, una ligera
  onda y la palabra actual saltando. En el mundo, las palabras se mecen y derivan, y suben notas a su alrededor.
- **Arcoíris**: cada letra de un color, que recorre la línea.
- **Colores del álbum**: colores tomados de la portada de la canción (Windows).
- **Clásico** (predeterminado): colores lisos, sin movimiento. Es el más ligero para los FPS: los demás estilos y la letra en el mundo dibujan más texto en cada fotograma.

**Fuente** (pestaña Pantalla) fija la fuente de la letra, en el HUD y en el mundo: la del juego, Neón, Neón cursiva, Arcade, Terminal, Píxel, Letrero, Retro, Manuscrita, Rotulador o Espacial; **Negrita** la engrosa. La vista previa al pie de la página de ajustes muestra tu letra tal como se verá. Los dos gatos del panel son una pareja nueva cada vez (**Gatos: Gatos al azar**), o elígelos con **Elegir mis gatos**.

La pestaña **Estilos** tiene looks listos (Limpio, Neón, MÚSICA, Ola arcoíris, Karaoke, Atardecer, RETRO, Medianoche, Soñador, PÓSTER): un clic fija estilo, fuente y colores a la vez; cada tarjeta se ve con su look.

### Dónde van las líneas

**Colocación** (pestaña Mundo, o el botón de ubicación del panel `;`) decide dónde van las líneas en el mundo, una
línea cada vez:

- **Delante** (por defecto): cada línea a unos 15 bloques frente a ti, a la derecha y a la izquierda por turnos, un poco
  por encima de los ojos, mirándote. Se queda donde está mientras caminas; a más de 7 bloques por segundo te acompaña
  (del todo desde 20), y las líneas nuevas salen más lejos y más grandes. **Distancia** y **Altura** la mueven.
- **Cielo**: cada línea en lo alto, en un anillo de 20 bloques a tu alrededor y 14 de alto, delante, a la derecha y a la
  izquierda por turnos, inclinada para mirarte.

Las líneas se ven a través de las paredes (**Ver a través de paredes**, activado por defecto). **Colores de la letra** (pestaña Pantalla, para Clásico y para Escena con tu color de resaltado): **Del entorno** (por defecto) tiñe la letra según lo que te rodea, en el HUD y en el mundo: ardiente junto al fuego o la lava, morada en un bosque distorsionado o cerca de endermen, verde cerca de zombis o en el campo verde; donde nada tiene color, conserva tu color de resaltado. **Colores fijos** usa los colores de texto y resaltado que elijas. Los ajustes que no cambian nada con tus demás opciones se ocultan. **Ubicación: HUD** las
muestra en tu pantalla.

## Diseños del HUD

En la pestaña HUD de Ajustes, **Diseño del HUD** cambia cómo se colocan las letras en pantalla (Escena las muestra en el
mundo):

- **Cinta**: las líneas sobre un panel suave.
- **Tarjeta**: una tarjeta de cristal oscuro con la canción, sus colores, un pequeño ecualizador, las líneas y una barra
  de progreso. Se queda cuando una canción no tiene letra.
- **Compacto**: una línea en una barra fina con una línea de progreso.
- **Flotante**: las líneas sin panel.

**Líneas visibles** fija 1, 3 o 5 líneas. Mientras suena una canción, una tarjeta con su portada, nombre, artista y tiempo queda arriba a la izquierda (pestaña Pantalla: **Tarjeta de reproducción**: Arriba derecha, Arriba izquierda o No; sin **Mantener la tarjeta** solo aparece 5 segundos al empezar una canción).

Mientras suena tu canción, la música de Minecraft se atenúa y vuelve después (**Bajar música de Minecraft**). Las letras
se ocultan 5 segundos después de pausar o parar tu música (**Ocultar en pausa**).

Canciones de un navegador (YouTube y similares): el nombre «Artist - Title (Official Video)» se divide y se limpia, y
un vídeo más largo que la canción aun así encuentra su letra; ajusta **Sincro de líneas** si el vídeo tiene intro. Sunny
Lyrics no puede leer los subtítulos de una página web: ningún mod de Minecraft ve dentro de tu navegador.

## Teclas

- **'** (apóstrofo): mostrar u ocultar las letras.
- **;**: abrir el panel de letras.
- **Pista anterior**, **Reproducir / pausa**, **Pista siguiente**: sin asignar hasta que elijas teclas.

Cámbialas en Opciones > Controles > Sunny Lyrics.

## El panel de letras

- **Sonando ahora**: la canción, tu reproductor y el tiempo, con **◀◀**, **−10 s**, **▶ ❚❚**, **+10 s** y **▶▶** para tu
  reproductor de música.
- **Sincro de líneas**: si las líneas salen pronto o tarde, pulsa **−50 −10 +10 +50** (ms) para esta canción; **↺**
  restablece.
- **Sincro de palabras**: si el relleno palabra a palabra va por delante o por detrás del canto, pulsa los mismos
  botones. Este se guarda para todas las canciones (también está en la página Ajustes).
- **Recargar archivos**, **Vaciar caché** y **Carpeta de letras**.
- **Fiestas…**, **Ajustes…**, **Ocultar letras** y **Hecho** abajo.

## Fiestas de escucha

Comparte lo que escuchas con todos los del servidor. Pulsa **Fiestas…** en el panel de letras:

- La lista muestra en vivo cada fiesta del servidor: el anfitrión, la canción y cuántos escuchan.
- **Unirse** para escuchar con ellos, **Salir** para parar, **Acabar** la tuya, o **Crear tu fiesta**. Pueden coexistir
  varias fiestas, una por anfitrión.
- **Como anfitrión** eliges la música: escribe una canción en **Cambiar canción** y pulsa Intro (Kopuz, o Spotify si
  reproduces Spotify y lo tienes conectado, reproduce la primera coincidencia), y usa **◀◀ −10 s ▶ ❚❚ +10 s ▶▶**. Todos
  siguen tu reproductor.
- **Compartir el control**: bajo tus controles, cada oyente tiene **Coanfitrión** (también puede cambiar la canción,
  pausar, saltar y mover ±10 s en tu reproductor) y **Hacer anfitrión** (cede la fiesta; sigues en ella como oyente).
- **Como miembro** ves la letra del anfitrión en el mismo momento. **Sonar en** elige cómo oyes la canción: **No**
  (solo letras, reprodúcela tú), **Spotify** o **Kopuz**. Sunny Lyrics nunca envía música: la reproduce tu propio
  reproductor.
- Una fiesta acaba cuando su anfitrión la acaba o sale del servidor. Requiere Sunny Lyrics en el servidor (o en un
  mundo individual abierto a LAN).

### Fiestas en Kopuz

Con **Sonar en: Kopuz**, Sunny Lyrics busca la canción del anfitrión en Kopuz (kopuz.moe, un reproductor de música
gratuito), la inicia en la posición del anfitrión, pausa y reanuda con él y la devuelve si se desajusta. Solo ten Kopuz
abierto; necesita la canción en tu biblioteca de Kopuz o en una de sus fuentes.

### Fiestas en Spotify

Con **Spotify Premium**, **Sonar en: Spotify** inicia cada canción en **tu propio Spotify** en la posición del
anfitrión. Necesita una aplicación de Spotify propia (Spotify solo lo permite así):

1. Inicia sesión en developer.spotify.com, abre el Dashboard y crea una aplicación.
2. Añade el URI de redirección `http://127.0.0.1:43127/callback` y marca **Web API**.
3. Copia el **Client ID** de la aplicación.
4. Pulsa **Configurar Spotify…** en la página Fiestas: abre `config/sunnylyrics/`. Pega el id en `spotify.json`:
   `{"client_id": "your id"}`.
5. Pulsa **Conectar Spotify** e inicia sesión en el navegador. Sunny Lyrics solo pide leer y controlar la reproducción.

- Spotify debe estar abierto en un dispositivo (este PC o tu móvil).
- Si eliges otra canción tú mismo, la fiesta deja de dirigir: pulsa **Volver a la fiesta** para regresar.
- Solo se guarda un token de sesión, en `config/sunnylyrics/spotify-token.json`. **Desconectar Spotify** lo borra.

## Ajustes

Todos los ajustes están en la página **Ajustes**: pulsa **Ajustes…** en el panel de letras, o **Config** para Sunny
Lyrics en la lista de mods. Los colores tienen **Elegir…**: arrastra en el cuadro y la barra de tono, haz clic en un
preajuste o escribe un código hex, y luego **Usar color**. Pestañas:

- **Pantalla**: dónde se muestran las letras, el estilo, los colores, la sombra del texto, la tarjeta de reproducción,
  la música del juego y ocultar en pausa.
- **HUD**: el diseño (Cinta, Tarjeta, Compacto, Flotante), líneas visibles, posición, tamaño, fondo y desplazamientos.
- **Mundo**: colocación, distancia, altura, tamaño del texto, brillo, destellos.
- **Sincro**: sincro de líneas y de palabras para todas las canciones, búsqueda en línea, tus archivos `.lrc`, letra
  simple.
- **Fiesta**: qué reproductor suena en las canciones de fiesta.

Apunta a un ajuste para ver qué hace. **‹ ›** cambian un número paso a paso, **« »** de diez en diez; **Restablecer
pestaña** devuelve la pestaña a sus valores predeterminados.
