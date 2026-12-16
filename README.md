# Lumen Viewer

Un visor de fotos para Windows, escrito en Rust, con el mismo *feel* del viejo Picasa Photo
Viewer: se abre al instante desde el Explorador, pone una sábana oscura translúcida sobre el
escritorio, deja la foto centrada encima y esconde la barra de acciones hasta que acercas el
ratón.

Es una reimplementación limpia y con nombre propio: no usa el código, los iconos ni la marca
del programa original. Lo que sí reproduce son sus reglas y sus números, leídos del programa
y anotados en [`MECHANICS.md`](MECHANICS.md) con la dirección exacta de donde salió cada uno.

## Qué hace

* Arranca directo en la foto: sin ventana de carga, sin biblioteca, sin catálogo.
* Fondo oscuro translúcido sobre el escritorio, foto centrada encima, sin bordes de ventana.
* Barra flotante abajo, translúcida, que se oculta sola a los 2 segundos y vuelve cuando
  mueves el ratón o lo acercas a la parte baja de la pantalla.
* Arranque en pantalla completa (se puede cambiar).
* Rueda del ratón configurable: hace zoom, o pasa a la foto siguiente. **Ctrl siempre hace
  lo contrario** de lo que esté configurado.
* Recorre la carpeta de la foto abierta, ordenada por nombre, con la siguiente y la anterior
  ya descodificadas en segundo plano, para que el cambio sea inmediato.
* Zoom a escala real (1:1) o ajustado a la ventana, con arrastre para mover la foto ampliada.
* Girar 90° en los dos sentidos.
* Enviar a la papelera, con confirmación.
* Lee JPEG, PNG, GIF, BMP, WebP y TIFF, y respeta la orientación EXIF al abrir.
* Pinta por GPU (quad con textura) y reduce con un filtro de calidad en el procesador, así
  que una foto de 24 MP se ve limpia y se mueve con fluidez.

## Abrir con otro programa

El botón de la barra ofrece los programas que **este** equipo tiene para ese tipo de
archivo. Nada está codificado: la lista se lee del registro de Windows en el momento de
abrir el menú, de los mismos sitios que mira el Explorador —
`HKCU\…\Explorer\FileExts\<ext>\OpenWithList` (lo que tú ya has usado, en su orden) y los
`OpenWithProgids` del tipo—, y cada candidato se resuelve a un ejecutable real por
`HKCR\Applications\<exe>\shell\open\command` y por `App Paths`.

En un equipo sin Photoshop, Photoshop no aparece. La última fila, *Elegir otro programa…*,
abre el diálogo «Abrir con» propio de Windows, que siempre acierta y nunca hay que mantener.

## Carrusel de la carpeta

Sobre la barra, una tira con las fotos de la carpeta, la actual marcada, y clic para saltar
a cualquiera. Se descodifica solo lo que está a la vista y se apaga con `filmstrip` en los
ajustes.

Cómo se cargan, que es lo que decide si la tira se siente rápida o no:

* **La cola es una pila, no una fila.** Lo último que pediste —lo que estás mirando— se
  atiende primero. Antes era una cola corriente: al desplazarte rápido se llenaba de
  peticiones de fotos que ya habían salido de la pantalla, y lo que tenías delante esperaba
  detrás de ellas. Pasado un tope se descartan las más viejas, que son justamente las que
  ya no se ven, y al cambiar de carpeta se tira lo que quedara pendiente.
* **Varios descodificadores** (hasta 4, dejando un núcleo libre) en vez de uno.
* **No se lee el archivo entero para dibujar 56 píxeles.** Casi todo trae ya una versión
  pequeña de sí mismo y se usa esa: la miniatura EXIF de las fotos de cámara y de móvil,
  la miniatura propia de los RAW, y la vista previa que los PSD guardan en sus *image
  resources* (de los que solo se lee la cabecera, no el documento).

Medido en una carpeta real, con el archivo ya en caché del sistema para que la comparación
sea de descodificación contra descodificación y no de disco:

| Archivo | Leyendo todo | Ruta reducida |
|---|---|---|
| Foto de móvil con EXIF | 109 ms | **1 ms** |
| RAW `.CR2` de Canon | 165 ms | **21 ms** |
| PSD de 20 MB | 197 ms | **0 ms** |
| PNG sin miniatura | 30 ms | 30 ms |

En archivos que no traen miniatura no hay ganancia, y tampoco pérdida: solo se busca en los
formatos que pueden tenerla. La medición está en `src/main.rs` y se repite con
`LUMEN_BENCH_DIR=<carpeta> cargo test --release -- --ignored --nocapture preview`.

**El visor original no tiene esto.** La tira de miniaturas que mucha gente recuerda era del
organizador, no del visor. Es un agregado.

## Dos formas de abrirlo

**Con una foto** — doble clic en el Explorador, o arrastrada sobre el ejecutable: se abre el
visor directo, como siempre.

**Sin nada** — desde el menú inicio: se abre la pantalla de inicio, que es un **lanzador, no
una biblioteca**. No indexa nada, no guarda miniaturas en disco y no deja ningún proceso en
segundo plano: lee las carpetas en el momento en que las abres.

* Carpetas recientes (las últimas 12) y carpetas fijadas con ★, en tu propio orden.
* Accesos directos a Imágenes, Escritorio y Descargas.
* Rejilla de miniaturas de la carpeta abierta; las miniaturas se descodifican solo para las
  celdas que están a la vista.
* Soltar una foto o una carpeta sobre la ventana.
* **Pegar** (Ctrl+V): abre el archivo copiado en el Explorador, o muestra directamente una
  captura de pantalla que esté en el portapapeles.
* Ajustes.

Queda fuera a propósito: álbumes, etiquetas, caras, importar y exportar. Ahí empieza el
organizador, que es otro programa.

## Formatos

| Familia | Extensiones | Cómo |
|---|---|---|
| Fotos | JPEG, PNG, GIF, BMP, WebP, TIFF | nativo, con orientación EXIF |
| Photoshop | `.psd`, `.psb` | **solo la composición aplanada**, de lectura |
| Illustrator | `.ai` | **solo la primera página**, de lectura |
| RAW de cámara | CR2, CR3, CRW, NEF, NRW, ARW, SRF, SR2, RAF, ORF, RW2, PEF, DNG, IIQ | la vista previa que incrustó la cámara |
| HEIC / AVIF | `.heic`, `.heif`, `.hif`, `.avif`, `.jxr` | vía WIC, el decodificador de Windows |

Tres advertencias que conviene saber de antemano:

* Un **PSD** se ve a resolución completa solo si está en **RGB o escala de grises** y
  Photoshop lo guardó con *Maximizar compatibilidad* (es esa opción la que escribe la
  composición aplanada dentro del archivo). Nunca se dibujan las capas.

  Los PSD en **CMYK** —casi todo lo de imprenta—, Lab o duotono no se pueden leer a tamaño
  completo. En esos casos el visor cae a la **vista previa en RGB** que Photoshop incrusta en
  todos sus archivos: se ve, pero pequeña, de un par de cientos de píxeles. Es exactamente la
  misma "dificultad" con la que Picasa abría estos archivos.
* Un **.ai** solo se puede mostrar si Illustrator lo guardó con *Crear archivo PDF
  compatible* — los `.ai` son PDF por dentro. Hace falta `pdfium.dll` junto al ejecutable
  (o instalada en el sistema); sin ella los `.ai` avisan y el resto sigue funcionando.
  La que se usa aquí es la compilación `win-x64` de
  [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) (chromium/8206),
  copiada junto al ejecutable; su licencia queda en `pdfium-LICENSE.txt`.
* **HEIC** necesita la *Extensión de imagen HEVC* de la Microsoft Store, y AVIF en Windows 10
  la *Extensión de imagen AV1*. Son códecs del sistema, no del visor.

De un **RAW** se muestra el JPEG a tamaño completo que escribió la cámara, no un revelado de
los datos del sensor: lleva el color que la cámara decidió y hace que un RAW de 45 MP se abra
al instante en vez de después de un segundo de proceso.

## «Abrir en Lumen Viewer» en el menú de carpetas

```
lumen_viewer.exe --register-shell      # añadir
lumen_viewer.exe --unregister-shell    # quitar
```

También está el botón en la pantalla de inicio. Escribe dos entradas bajo
`HKEY_CURRENT_USER\Software\Classes`, así que **no pide permisos de administrador** y no
toca a los demás usuarios del equipo:

| Clave | Argumento | Cuándo aparece |
|---|---|---|
| `Directory\shell` | `%1` | clic derecho sobre el icono de una carpeta |
| `Directory\Background\shell` | `%V` | clic derecho en el vacío, dentro de una carpeta |

El argumento no es el mismo en los dos casos: en el fondo de la carpeta `%1` llega vacío y hay
que usar `%V`. Es el error clásico de esta función.

En **Windows 11** son entradas clásicas, así que salen dentro de *Mostrar más opciones*
(o con Shift+F10), no en el menú corto nuevo. Entrar al menú corto exige empaquetar la
aplicación con un *sparse package* y un manejador COM `IExplorerCommand`; no está hecho.

## Iconos

Los de la barra son de [Lordicon](https://lordicon.com), familia `wired`, estilo `flat`,
de la parte gratuita del catálogo. Están rasterizados a 72 px (el triple del tamaño al
que se dibujan) y empotrados en el ejecutable: los enlaces que entrega su API caducan en
minutos y sus propias normas piden alojarlos uno mismo. Qué icono es cada cual está en
`assets/icons/ORIGEN.json`.

Dos cosas que su catálogo no tiene y que conviene saber si alguien los cambia: **no hay
una X de cerrar** ni nada para **pantalla completa** (ese es una flecha saliendo de un
cuadro, lo más cercano que existe). La X se sigue dibujando a mano en `draw_icon`, que es
también el recurso cuando falta cualquier otro.

Su plan gratuito exige **atribución dentro de la aplicación**: está en el panel de
ajustes. Si se añaden o cambian iconos hay que reportarlos a `POST /v1/download/track`.
**El token de la API no está en el repositorio y no debe estarlo** — es de quien compila,
no de la compilación.

El icono de la aplicación va en dos sitios distintos: dentro del ejecutable, puesto por
`build.rs` al compilar (lo que ve el Explorador), y en la ventana en marcha, puesto por
`main` (la barra de tareas y Alt+Tab).

## Compilar

Hace falta Rust estable (probado con 1.100) en Windows:

```
cargo build --release
```

El resultado es un único ejecutable: `target\release\lumen_viewer.exe`.

Para abrir una foto:

```
target\release\lumen_viewer.exe "C:\ruta\a\mi\foto.jpg"
```

Para ponerlo como visor por defecto, basta con asociarlo desde *Abrir con → Elegir otra
aplicación* en el Explorador.

### Opciones de línea de comandos

| Opción | Qué hace |
|---|---|
| `<foto>` | abre esa foto y recorre su carpeta |
| `<carpeta>` | abre la pantalla de inicio en esa carpeta |
| *(nada)* | abre la pantalla de inicio |
| `--fullscreen` | fuerza pantalla completa |
| `--windowed` | fuerza ventana |
| `--register-shell` | añade «Abrir en Lumen Viewer» al menú de carpetas y sale |
| `--unregister-shell` | lo quita y sale |
| `--screenshot <archivo.png>` | dibuja unos cuadros, guarda la imagen de la ventana y sale (lo usan las comprobaciones automáticas; no roba el foco) |

## Teclas

| Tecla | Qué hace |
|---|---|
| ← / → | foto anterior / siguiente |
| Esc | volver a la pantalla de inicio si vienes de ahí; si no, cerrar |
| Enter o F11 | pantalla completa |
| + / - | acercar / alejar (factor 1,15 por paso) |
| Supr | enviar a la papelera, con confirmación (Enter confirma, Esc cancela) |
| Rueda | zoom o pasar de foto, según el ajuste; **Ctrl** hace lo contrario |
| Doble clic | alternar tamaño real / ajustar a la ventana |
| Clic en el gris | fuera de la foto: devuelve la ventana a su estado normal |
| X arriba a la derecha | cerrar |
| Engranaje | abrir los ajustes (Esc los cierra) |
| Arrastrar | mover la foto, esté ampliada o no |

## Ajustes

El botón del engranaje en la barra abre un panel con las cuatro opciones que se pueden
cambiar; se guardan solas al tocarlas. El fondo translúcido y el arranque en pantalla
completa se aplican la próxima vez que abras el visor, igual que en el original.

También se pueden editar a mano en `%APPDATA%\LumenViewer\settings.json`. Son los mismos
cinco ajustes que llevaba el original, con sus mismos valores por defecto (leídos de su
código, ver `MECHANICS.md` §1):

```json
{
  "mouse_wheel_zoom": true,
  "transparent_background": true,
  "auto_hide_actionbar": true,
  "fullscreen_startup": true,
  "color_management": false
}
```

`color_management` está guardado pero todavía no hace nada: esta versión no aplica perfiles
de color de pantalla.

## Lo que no trae

El original es parte de un organizador de fotos, así que su barra tenía además botones para
subir a la web, marcar con estrella, abrir el organizador, la tira de miniaturas y el pase de
diapositivas. Nada de eso está aquí: esto es solo el visor.

Otras dos cosas que conviene tener claras:

* Una foto abierta **desde la pantalla de inicio** se dibuja sobre una ventana opaca, no sobre
  el escritorio. Si una ventana puede ser translúcida o no se decide al crearla y no se puede
  cambiar después; lo demás del *feel* (sin bordes, pantalla completa, la barra) sí se aplica.
  Abriendo la foto directamente desde el Explorador, el fondo translúcido funciona como debe.
* `color_management` se guarda pero todavía no hace nada.
