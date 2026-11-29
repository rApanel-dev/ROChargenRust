# ROChargenRust

Generador de imágenes de personajes de Ragnarok Online, escrito en Rust. Es la
evolución de la idea de **ROChargen**: recibe la apariencia de un personaje
(clase, sexo, peinado, colores, accesorios, arma…) y devuelve una imagen lista
para mostrar en la web, como en los rankings, el perfil o la ficha de la cuenta
de juego de [rApanel](https://rapanel.playgame.cl).

> Estado: **versión 0.1** (fases 0 a 5). Ya dibuja personajes
> completos (cuerpo, cabeza, tintes, accesorios, arma, escudo, capa y sombra)
> desde el cliente real, quietos o animados, en PNG, WebP, APNG o GIF, desde
> la consola o como **servicio HTTP** listo para instalar
> ([docs/INSTALAR.md](docs/INSTALAR.md)).

## Objetivos

- **Más definición**: salida a 1× hasta 8× con escalado *pixel art* (sin
  borrosidad), PNG y WebP, y animaciones en APNG y GIF (guardia, caminar,
  atacar).
- **Más contenido**: las 8 direcciones; todas las clases, incluidas 3.ª, 4.ª,
  Doram y monturas; tintes de pelo y de ropa; accesorios alto, medio y bajo;
  capas, armas y escudos con su orden de capas; monstruos y NPCs; cabeza sola
  para avatares; tarjeta de firma.
- **Más formatos de cliente**: GRF 0x200 y 0x300, carpeta `data/` suelta y
  lectura por HTTP desde el *remote client* de roBrowser. Las tablas `.lub`
  se leen en texto sin ejecutar código; si un cliente solo las trae
  compiladas, esa parte se omite con un aviso claro.
- **API sin base de datos**: el servicio no se conecta a la base del juego.
  Recibe la apariencia por parámetros; el panel los arma desde la tabla `char`.
- **Buenas prácticas**: caché por contenido con ETag, validación estricta de
  parámetros, pruebas con imágenes de referencia, *fuzzing* de los lectores,
  integración continua, imagen Docker y versionado semántico.

## Regla de oro: sin archivos del juego

Este repositorio **nunca** incluye archivos de Gravity: ni sprites (`.spr`,
`.act`, `.pal`), ni tablas Lua/LUB, ni GRF. El generador los lee del **cliente
del propio servidor** que lo instala. Las pruebas usan sprites **sintéticos**
que genera el propio proyecto. El `.gitignore` bloquea esas extensiones para
evitar subirlas por error.

## Piezas

| Pieza | Qué es |
|---|---|
| `rochargen-formats` | Librería: lee GRF, SPR, ACT, PAL, IMF y las tablas Lua del cliente (sin ejecutar código). Sin red ni base de datos. |
| `rochargen-server` | Servicio HTTP: `GET /character?…` y `GET /health`, con validación estricta, caché en memoria, `ETag`/`304` y límite de dibujos simultáneos. |
| `rochargen` (binario) | Un solo programa: herramienta de consola (inspeccionar el cliente, convertir sprites, dibujar personajes) y el servicio (`rochargen servir`). |
| `rochargen-render` | Composición del personaje (cuerpo, cabeza, tintes, accesorios, arma, escudo, capa y sombra, con el orden de capas del cliente), lienzo recortado o fijo, animaciones y salida en PNG, WebP, APNG y GIF. |

## Fases

| Fase | Contenido |
|---|---|
| F0 ✅ | Repositorio, licencia, estructura y compilación en Docker |
| F1 ✅ | Lectores: GRF 0x200 (con cifrado), cliente completo (`DATA.INI` + `data/`), SPR, ACT, PAL e IMF. Pendiente: GRF 0x300 |
| F2 ✅ | Composición: tablas Lua en texto (las funciones se saltan sin ejecutarse), 51 clases, cuerpo, cabeza, tintes, accesorios, arma, escudo, capa, sombra, 8 direcciones, orden de capas (IMF y tablas del cliente) y aviso para tablas compiladas |
| F3 ✅ | Salida: PNG, WebP, APNG y GIF; escalado 1-8; lienzo recortado o fijo (podio); animaciones con lienzo común |
| F4 ✅ | Servicio HTTP con caché y `ETag`, configuración por archivo o variables, binario estático + systemd, imagen Docker de 4 MB y ejemplos para nginx y Apache |
| F5 ✅ | Integración con rApanel (podio de los rankings, cabeza en la lista de personajes, figura completa en la ficha), modo «solo cabeza» (`view=head`), instalador `install.sh` y versiones publicadas con el binario y su sha256 |
| F6 | Documentación y versión 1.0 |

## Instalar el servicio

En un Linux con systemd, un solo comando lo deja funcionando (y configura
rApanel si está en el mismo servidor):

```bash
curl -fsSLO https://github.com/rApanel-dev/ROChargenRust/releases/latest/download/install.sh
sudo bash install.sh
```

También se puede instalar a mano: binario + systemd, Docker o compilando
desde el código. Los pasos, la configuración y los ejemplos para nginx y
Apache están en **[docs/INSTALAR.md](docs/INSTALAR.md)**. Después, cualquier
web lo usa así:

```html
<img src="/chargen/character?job=4008&hair=5&weapon=2&shield=1&canvas=podium&scale=2">
```

## Compilar

No hace falta instalar Rust: se compila dentro de Docker.

```bash
docker build -t rochargenrust .                       # imagen (4 MB)
docker build --target binario --output dist .         # solo el binario estático
docker run --rm rochargenrust --version
```

## Usar el CLI

Monta la carpeta del cliente (la que tiene `DATA.INI`) en solo lectura:

```bash
C="docker run --rm -v /ruta/al/cliente:/cliente:ro -v $PWD:/salida rochargenrust"

$C cliente /cliente                                    # DATA.INI y sus GRF
$C grf info /cliente/data.grf                          # versión y cantidad de archivos
$C grf listar /cliente/data.grf "머리통\남" --limite 20  # buscar rutas
$C act info "data\sprite\인간족\몸통\남\초보자_남.act" --cliente /cliente
$C spr png "data\sprite\인간족\머리통\남\1_남.spr" 0 /salida/cabeza.png \
   --cliente /cliente --pal "data\palette\머리\머리1_남_5.pal" --escala 3
```

## Dibujar un personaje

```bash
$C personaje /salida/lord-knight.png --cliente /cliente \
   --clase 4008 --peinado 5 --color-pelo 3 --arriba 706 \
   --arma 2 --escudo 1 --capa 1 --podio --escala 2
$C personaje /salida/lord-knight.gif --cliente /cliente \
   --clase 4008 --peinado 5 --arma 2 --accion 1 --direccion 1 --animar
$C clases /cliente        # qué clases tienen sprite en este cliente
```

**Apariencia** (los mismos datos que guarda la tabla `char` de rAthena):
`--clase` (ID de rAthena), `--sexo m|f`, `--peinado`, `--color-pelo`,
`--color-ropa`, `--arriba`/`--medio`/`--abajo` (IDs de vista de los
accesorios), `--arma`, `--escudo` y `--capa` (IDs de vista), `--sin-sombra`.

**Pose:** `--accion` (0 parado, 1 caminando, 2 sentado, 3 recogiendo, **4 en
guardia, la pose por defecto**, 5 atacando…), `--direccion` (0-7),
`--fotograma` y `--cabeza` (0-2: hacia dónde mira la cabeza parado o
sentado). El cliente oculta el arma y el escudo con el personaje parado: se
ven en guardia y al atacar.

**Salida:** el formato sale de la extensión: `.png`, `.webp` (sin pérdida) o
`.gif`. Con `--animar` se dibujan todos los fotogramas de la acción, con sus
demoras, en APNG (`.png`) o GIF (`.gif`). El GIF tiene transparencia de 1 bit:
la sombra se dibuja con un punteado. `--escala 1-8` agranda píxel a píxel.
Sin más opciones, la imagen se recorta al contenido; `--lienzo 120x160` usa
un lienzo fijo con los pies centrados, y `--podio` usa 180×150 con los pies en
el mismo punto, para que varias figuras queden alineadas.

## Pruebas

```bash
cargo test --workspace                                   # archivos sintéticos
ROCHARGEN_CLIENTE=/ruta/al/cliente cargo test --test cliente_real -- --nocapture
```

La segunda usa un cliente real (opcional; no corre en la integración continua).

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
