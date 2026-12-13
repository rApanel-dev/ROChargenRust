# ROChargenRust

Genera las imágenes de los personajes de tu servidor de **Ragnarok Online**
para mostrarlas en la web: rankings, perfiles, fichas de personaje o lo que
quieras. Recibe la apariencia de un personaje (clase, sexo, peinado, colores,
accesorios, arma…) y devuelve la imagen, dibujada con los archivos de **tu
propio cliente del juego**.

Funciona con cualquier sitio web y está **optimizado para
[rApanel](https://rapanel.playgame.cl)**, que lo usa para el podio de los
rankings, las cabezas de la lista de personajes y la figura de cada personaje.
Es la evolución de la idea de **ROChargen**, escrita desde cero en Rust.

## Qué hace

- Dibuja el personaje completo: cuerpo, cabeza, peinado, tintes de pelo y de
  ropa, accesorios (alto, medio y bajo), arma, escudo, capa y sombra, con el
  mismo orden de capas que el juego.
- Las 8 direcciones y todas las poses: parado, sentado, en guardia,
  caminando, atacando…
- Solo la cabeza, para avatares y listas.
- Imágenes de ítems: el ícono y la imagen grande de cada ítem, sacados de tu
  cliente (`GET /item`), con el fondo magenta transparente.
- Monstruos: un GIF animado de cada monstruo, de pie o caminando, por su ID de rAthena
  (`GET /mob`), con el sprite que indican las tablas de tu cliente.
- PNG y WebP; animaciones en APNG y GIF; escalado sin borrosidad (*pixel art*).
- Lienzo fijo para alinear varias figuras (por ejemplo, un podio), con los pies centrados o en el punto que elijas (`canvas=290x205@145,155`).
- Todas las clases: básicas, segundas, trascendidas, terceras, cuartas,
  extendidas (Kagerou, Oboro, Rebellion, Star Emperor, Soul Reaper, Hyper
  Novice…) y Doram (Summoner, Spirit Handler), con sus monturas.
- Respeta lo que tenga tu cliente: peinados, paletas de colores y accesorios
  propios, carpeta `data/` suelta y GRF.
- Nota solo los parches: si cambias los GRF, vuelve a abrir el cliente en un
  minuto, sin reiniciar.
- Funciona con clientes oficiales recientes: GRF 0x200 y 0x300, tablas Lua en
  texto o compiladas y sin `DATA.INI`.
- Rápido y liviano: un solo programa de unos 3 MB, con caché y `ETag`.
- Seguro: no se conecta a la base de datos del juego, no ejecuta código del
  cliente y corre sin permisos.

## Instalar

En un Linux con systemd, un solo comando lo deja funcionando:

```bash
curl -fsSLO https://github.com/rApanel-dev/ROChargenRust/releases/latest/download/install.sh
sudo bash install.sh
```

Todo queda en **una sola carpeta**, siempre la misma:

```
/srv/rochargen/
├── LEEME.txt          qué es cada cosa y los comandos útiles
├── rochargen          el programa
├── rochargen.toml     la configuración
└── cliente/           AQUÍ va tu cliente del juego
```

El instalador descarga el programa (y verifica que no esté alterado), arma esa
carpeta, deja el servicio en marcha y, si encuentra **rApanel** en el mismo
servidor, lo configura para mostrar las figuras. Para actualizar, vuelve a
correrlo.

También puedes instalarlo a mano, con Docker o compilándolo, y tener varios
clientes en un mismo servidor. Todo está en
**[docs/INSTALAR.md](docs/INSTALAR.md)**.

## Lo que necesitas

- Un servidor Linux x86_64.
- **Tu cliente del juego en `/srv/rochargen/cliente`**: sus GRF, el `DATA.INI`
  si lo tiene y la carpeta `data/` si la usas. Si tienes roBrowser, el instalador te ofrece
  enlazar su cliente sin copiar nada. Qué subir y cómo, en
  [docs/INSTALAR.md](docs/INSTALAR.md#subir-tu-cliente) y en el `LEEME.txt` que
  el instalador deja dentro de la carpeta.

ROChargenRust **no incluye ningún archivo del juego**: lee los de tu cliente,
en solo lectura. Por eso las figuras se ven exactamente como en tu servidor,
con tus peinados, colores y accesorios personalizados.

## Usarlo en tu web

Con el servicio publicado en tu sitio (ejemplos para nginx y Apache en
[docs/INSTALAR.md](docs/INSTALAR.md)), cada figura es una imagen:

```html
<img src="/chargen/character?job=4008&sex=m&hair=5&hair_color=3&weapon=2&shield=1&canvas=podium&scale=2"
     alt="Lord Knight">
```

Los datos son los mismos que guarda la tabla `char` de rAthena: tu web los
lee de la base de datos y arma la dirección. La lista completa de parámetros
está en [docs/INSTALAR.md](docs/INSTALAR.md#parámetros-de-character).

Los ítems se piden por su nombre de sprite (`identifiedResourceName` del
itemInfo de tu cliente):

```html
<img src="/chargen/item?sprite=빨간포션&tipo=icono" alt="Red Potion">
```

Detalle en [docs/INSTALAR.md](docs/INSTALAR.md#parámetros-de-item).

Los monstruos se piden por su ID; la respuesta es un GIF animado del monstruo
de pie o, con `accion=caminar`, caminando a su velocidad:

```html
<img src="/chargen/mob?id=1002" alt="Poring">
<img src="/chargen/mob?id=1002&accion=caminar&velocidad=400" alt="Poring">
```

Detalle en [docs/INSTALAR.md](docs/INSTALAR.md#parámetros-de-mob).

Con **rApanel** no hace falta nada de esto: el instalador lo configura y el
panel arma las imágenes solo. Si tu rApanel tiene la sección **Archivos GRF**,
sube los GRF ahí: ROChargenRust los usa directamente.

## Herramienta de consola

El mismo programa sirve para dibujar personajes sin el servicio, por ejemplo
para probar tu cliente o generar imágenes sueltas:

```bash
rochargen personaje lord-knight.png --cliente /ruta/al/cliente \
   --clase 4008 --peinado 5 --color-pelo 3 --arriba 706 \
   --arma 2 --escudo 1 --capa 1 --podio --escala 2
rochargen personaje lord-knight.gif --cliente /ruta/al/cliente \
   --clase 4008 --peinado 5 --arma 2 --accion 1 --direccion 1 --animar
rochargen monstruo poring.gif --cliente /ruta/al/cliente --id 1002
rochargen monstruo poring.gif --cliente /ruta/al/cliente --id 1002 \
   --accion caminar --velocidad 400
rochargen clases /ruta/al/cliente       # qué clases tienen sprite en tu cliente
rochargen cliente /ruta/al/cliente      # qué GRF y carpetas encontró
```

**Apariencia:** `--clase` (ID de rAthena), `--sexo m|f`, `--peinado`,
`--color-pelo`, `--color-ropa`, `--arriba`/`--medio`/`--abajo` (IDs de vista
de los accesorios), `--arma`, `--escudo`, `--capa`, `--sin-sombra` y
`--solo-cabeza`.

**Pose:** `--accion` (0 parado, 1 caminando, 2 sentado, 3 recogiendo, **4 en
guardia, por defecto**, 5 atacando…), `--direccion` (0-7) y `--cabeza` (0-2:
hacia dónde mira la cabeza parado o sentado). El juego oculta el arma y el
escudo con el personaje parado: se ven en guardia y al atacar.

**Salida:** el formato sale de la extensión (`.png`, `.webp` o `.gif`).
`--animar` dibuja todos los fotogramas (APNG o GIF), `--escala 1-8` agranda
píxel a píxel, `--lienzo 120x160` usa un lienzo fijo (`--lienzo 290x205@145,155`
pone los pies en 145,155) y `--podio`, uno de
180×150 con los pies en el mismo punto.

## Para desarrolladores

### Compilar

No hace falta instalar Rust: se compila dentro de Docker.

```bash
docker build -t rochargenrust .                       # imagen Docker (4 MB)
docker build --target binario --output dist .         # solo el programa (dist/rochargen)
```

Con Rust 1.91 o más nuevo también sirve `cargo build --release -p rochargen-cli`.

### Piezas

| Pieza | Qué es |
|---|---|
| `rochargen-formats` | Lee GRF, SPR, ACT, PAL, IMF, BMP y las tablas Lua del cliente (sin ejecutar código). |
| `rochargen-render` | Arma el personaje con el orden de capas del juego y genera PNG, WebP, APNG y GIF. |
| `rochargen-server` | El servicio HTTP: `GET /character`, `GET /item`, `GET /mob` y `GET /health`. |
| `rochargen` | El programa: herramienta de consola y servicio (`rochargen servir`). |

### Pruebas

Las pruebas comprueban que ROChargenRust lee bien los formatos del cliente y
dibuja bien los personajes. Como el repositorio no puede incluir archivos del
juego, usan **archivos sintéticos** que generan las propias pruebas: GRF,
sprites y animaciones pequeñas, hechas a medida para cada caso. Corren solas en
cada cambio (integración continua de GitHub):

```bash
cargo test --workspace
```

Si modificas los lectores, puedes probarlos además **contra tu propio
cliente** (opcional; no corre en GitHub porque necesita los archivos del
juego):

```bash
ROCHARGEN_CLIENTE=/ruta/al/cliente cargo test --test cliente_real -- --nocapture
```

El `.gitignore` bloquea los archivos del juego (`.grf`, `.spr`, `.act`, `.pal`,
`.lub`…) para que nadie los suba por error.

## Créditos

Inspirado en **ROChargenPHP** de Vincent Thibault (KeyWorld), que mostró cómo
dibujar personajes de Ragnarok Online en la web. ROChargenRust es una
implementación nueva, escrita desde cero a partir de la descripción de los
formatos del cliente: no contiene código de ROChargenPHP.

Ragnarok Online es una marca de Gravity Co., Ltd. Este proyecto no está
afiliado a Gravity.

## Licencia

GNU Affero General Public License v3.0 con la condición **Commons Clause**
(igual que rApanel): puedes usarlo, estudiarlo y modificarlo publicando tus
cambios, pero **no venderlo**. Ver [LICENSE](LICENSE).
