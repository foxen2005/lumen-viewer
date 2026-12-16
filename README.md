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

## Compilar

Hace falta Rust estable (probado con 1.100) en Windows:

```
cd app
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
| `--fullscreen` | fuerza pantalla completa |
| `--windowed` | fuerza ventana |
| `--screenshot <archivo.png>` | dibuja unos cuadros, guarda la imagen de la ventana y sale (lo usan las comprobaciones automáticas; no roba el foco) |

## Teclas

| Tecla | Qué hace |
|---|---|
| ← / → | foto anterior / siguiente |
| Esc | cerrar |
| Enter o F11 | pantalla completa |
| + / - | acercar / alejar (factor 1,15 por paso) |
| Supr | enviar a la papelera, con confirmación (Enter confirma, Esc cancela) |
| Rueda | zoom o pasar de foto, según el ajuste; **Ctrl** hace lo contrario |
| Doble clic | alternar tamaño real / ajustar a la ventana |
| Engranaje | abrir los ajustes (Esc los cierra) |
| Arrastrar | mover la foto cuando está más grande que la ventana |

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
