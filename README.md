# ROChargenRust

Generador de imágenes de personajes de Ragnarok Online, escrito en Rust. Es la
evolución de la idea de **ROChargen**: recibe la apariencia de un personaje
(clase, sexo, peinado, colores, accesorios, arma…) y devuelve una imagen lista
para mostrar en la web, como en los rankings, el perfil o la ficha de la cuenta
de juego de [rApanel](https://github.com/rApanel-dev/rapanel).

> Estado: **en desarrollo (fase 2 en curso)**. Ya dibuja personajes
> completos (cuerpo, cabeza, tintes y accesorios) desde el cliente real.

## Objetivos

- **Más definición**: salida a 1×, 2× y 3× con escalado *pixel art* (sin
  borrosidad), PNG y WebP, y animaciones (caminar, atacar, sentarse).
- **Más contenido**: las 8 direcciones; todas las clases, incluidas 3.ª, 4.ª,
  Doram y monturas; tintes de pelo y de ropa; accesorios alto, medio y bajo;
  capas, armas y escudos con su orden de capas; monstruos y NPCs; cabeza sola
  para avatares; tarjeta de firma.
- **Más formatos de cliente**: GRF 0x200 y 0x300, carpeta `data/` suelta y
  lectura por HTTP desde el *remote client* de roBrowser. Las tablas `.lub`
  compiladas se leen con un intérprete Lua embebido.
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
| `rochargen` (CLI) | Herramienta de consola para inspeccionar el cliente y convertir sprites a PNG. |
| `rochargen-render` | Composición del personaje: cuerpo, cabeza, tintes y accesorios encajados por sus anclajes. |
| `rochargen-server` | *(fase 4)* Servicio HTTP para usar desde cualquier web: `<img src="…/character?…">`. |

## Fases

| Fase | Contenido |
|---|---|
| F0 ✅ | Repositorio, licencia, estructura y compilación en Docker |
| F1 ✅ | Lectores: GRF 0x200 (con cifrado), cliente completo (`DATA.INI` + `data/`), SPR, ACT, PAL e IMF. Pendiente: GRF 0x300 |
| F2 🔶 | Hecho: tablas Lua en texto, 51 clases, cuerpo, cabeza, tintes de pelo y ropa, accesorios alto/medio/bajo, 8 direcciones. Pendiente: arma, escudo, capa, sombra, orden de capas de espaldas (IMF) y `.lub` compilados |
| F3 | Salida: PNG/WebP, escalado, recorte centrado y animaciones |
| F4 | Servicio HTTP con caché, configuración por variables y Docker |
| F5 | Integración con rApanel |
| F6 | Documentación y versión 1.0 |

## Compilar

No hace falta instalar Rust: se compila dentro de Docker.

```bash
docker build -t rochargenrust:dev .
docker run --rm rochargenrust:dev --version
```

## Usar el CLI

Monta la carpeta del cliente (la que tiene `DATA.INI`) en solo lectura:

```bash
C="docker run --rm -v /ruta/al/cliente:/cliente:ro -v $PWD:/salida rochargenrust:dev"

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
   --clase 4008 --peinado 5 --color-pelo 3 --arriba 706 --escala 3
$C clases /cliente        # qué clases tienen sprite en este cliente
```

Parámetros: `--clase` (ID de rAthena), `--sexo m|f`, `--peinado`, `--color-pelo`,
`--color-ropa`, `--arriba`/`--medio`/`--abajo` (IDs de vista de los accesorios),
`--accion` (0 parado, 1 caminando, 2 sentado), `--direccion` (0-7), `--fotograma`
y `--escala`. Son los mismos datos que guarda la tabla `char` de rAthena.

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
