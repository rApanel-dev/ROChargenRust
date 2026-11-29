# Instalar el servicio de ROChargenRust

ROChargenRust dibuja los personajes de tu servidor de Ragnarok Online a partir
del **cliente del juego** y los entrega como imágenes por HTTP:

```html
<img src="/chargen/character?job=4008&sex=m&hair=5&hair_color=3&weapon=2&shield=1&canvas=podium&scale=2"
     alt="Lord Knight">
```

No se conecta a la base de datos del juego: tu web (rApanel u otro panel)
lee la tabla `char` y arma la dirección con esos datos.

Todo cabe en **un solo binario**, `rochargen`, que trae la herramienta de
consola y el servicio (`rochargen servir`).

## Lo que necesitas

- Un servidor Linux x86_64 (el binario es estático: corre en cualquier
  distribución).
- **Los archivos de tu cliente** de Ragnarok Online en el servidor: el
  `DATA.INI` y sus GRF (versión 0x200). ROChargenRust **solo los lee** desde el
  disco; no los publica en la web.
  - **Si usas roBrowser**, ya están en el servidor: el instalador usa la
    carpeta `remote-client/resources`.
  - **Si no usas roBrowser**, sube una copia a `/srv/rochargen/cliente` (ver
    «Subir tu cliente al servidor»).
- Si el cliente tiene carpeta `data/` suelta, se lee primero (como el juego)
  y **sin distinguir mayúsculas**, igual que en Windows.
- Las tablas Lua del cliente (`accessoryid.lub`, `weapontable.lub`…) en texto.
  Si alguna está compilada, esa parte (por ejemplo, las armas) no se dibuja y
  `/health` lo avisa.

## Subir tu cliente al servidor

Si no usas roBrowser, tu cliente está en tu PC (o en el instalador que
descargan los jugadores). Sube una copia a la carpeta estándar:

```
/srv/rochargen/cliente
```

(En una instancia con nombre, `/srv/rochargen/NOMBRE`.) Si la carpeta no
existe, el instalador la crea y te avisa.

**Qué subir:** los archivos de datos de tu cliente **actualizados**, es decir,
los mismos GRF y la misma carpeta `data/` que tienen tus jugadores después de
aplicar todas tus actualizaciones (las que reparte tu *patcher*). Si subes un
cliente viejo, lo que agregaste después (accesorios, peinados, paletas) no
aparecerá en las figuras. No hace falta todo:

- El `DATA.INI`.
- Los GRF que nombra el `DATA.INI` (por ejemplo, `data.grf`, `rdata.grf` y los
  tuyos).
- La carpeta `data/`, si tu cliente la usa (archivos sueltos, traducciones,
  tus paletas y peinados).

No hace falta el `.exe` (el que compilas con NEMO o WARP): ROChargenRust no
ejecuta el cliente, solo lee sus gráficos. Tampoco la música (`BGM`), `System`,
`AI`, los videos ni los archivos de parche (`.gpf`, `.thor`) sin aplicar.

**Cómo subirlo:** desde Windows, con WinSCP o FileZilla (SFTP); desde Linux,
con `scp` o `rsync`. Después deja los permisos legibles para todos y corre el
instalador:

```bash
sudo chmod -R a+rX /srv/rochargen/cliente
sudo bash install.sh
```

**Cuando publiques un parche nuevo:** sube de nuevo los archivos que cambiaron
y reinicia el servicio (`sudo systemctl restart rochargen`). Las figuras se
actualizan solas en los navegadores.

**Límite:** solo se leen GRF de versión **0x200**, la más común. Los GRF 0x300
(de más de 4 GB) todavía no están soportados.

Elige **una** de las formas de instalarlo.

## Instalación rápida (recomendada)

Un script que hace todo lo de la opción A: descarga el binario de la última
versión y **verifica su sha256**, busca la carpeta del cliente (primero
`/srv/rochargen/cliente`, después la de roBrowser), escribe `/etc/rochargen/rochargen.toml`, instala el servicio
systemd, lo arranca y lo prueba. Si encuentra **rApanel** en `/var/www`, le
agrega `RA_CHARGEN_URL` para que las figuras aparezcan solas.

```bash
curl -fsSLO https://github.com/rApanel-dev/ROChargenRust/releases/latest/download/install.sh
sudo bash install.sh
```

Se puede volver a correr para **actualizar** o reparar: conserva la
configuración. Opciones: `--cliente RUTA`, `--nombre NOMBRE` (ver «Varios
clientes en un servidor»), `--puerto N`, `--version vX.Y.Z`, `--rapanel RUTA`,
`--sin-rapanel` y `--si` (sin preguntas). Los mensajes salen
en español o en inglés según el idioma del sistema.

## Opción A: binario + systemd, paso a paso

Es la forma nativa: sin Docker, con un servicio de systemd que corre con un
usuario efímero sin permisos.

**1. Consigue el binario.** Compílalo con Docker en cualquier equipo (no hace
falta instalar Rust):

```bash
git clone https://github.com/rApanel-dev/ROChargenRust.git
cd ROChargenRust
docker build --target binario --output dist .
# → dist/rochargen
```

**2. Instálalo:**

```bash
sudo install -m 755 dist/rochargen /usr/local/bin/rochargen
rochargen --version
```

**3. Configúralo.** Copia el ejemplo y cambia `cliente` por la carpeta de tu
cliente:

```bash
sudo install -d -m 755 /etc/rochargen
sudo install -m 644 contrib/rochargen.toml /etc/rochargen/rochargen.toml
sudo nano /etc/rochargen/rochargen.toml
```

**4. Pruébalo a mano** (Ctrl+C para salir):

```bash
rochargen servir --config /etc/rochargen/rochargen.toml
# en otra terminal:
curl http://127.0.0.1:8095/health
curl -o prueba.png "http://127.0.0.1:8095/character?job=4008&hair=5"
```

**5. Déjalo como servicio:**

```bash
sudo install -m 644 contrib/systemd/rochargen.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now rochargen
systemctl status rochargen
journalctl -u rochargen -n 20
```

El servicio corre con `DynamicUser`: los GRF, el `DATA.INI` y el archivo de
configuración deben ser legibles por cualquier usuario (archivos 644,
carpetas 755).

## Opción B: Docker

```bash
git clone https://github.com/rApanel-dev/ROChargenRust.git
cd ROChargenRust
docker build -t rochargenrust .
```

Edita la ruta del cliente en `contrib/docker/docker-compose.yml` y levántalo:

```bash
docker compose -f contrib/docker/docker-compose.yml up -d
curl http://127.0.0.1:8095/health
```

La imagen pesa unos 4 MB: solo el binario, sin sistema operativo ni usuario
root.

## Opción C: compilar desde el código

Con Rust 1.91 o más nuevo, en cualquier plataforma:

```bash
cargo build --release -p rochargen-cli
./target/release/rochargen servir --config contrib/rochargen.toml
```

## Varios clientes en un servidor

Cada servicio lee **un** cliente del juego. Si en el mismo servidor tienes
varios sitios con clientes distintos (por ejemplo, producción y pruebas, o dos
servidores de juego), instala una **instancia con nombre** por cliente:

```bash
sudo bash install.sh --nombre pruebas --cliente /srv/clientes/pruebas --rapanel /var/www/pruebas
```

- Crea el servicio `rochargen@pruebas` (plantilla `rochargen@.service`) con su
  configuración en `/etc/rochargen/pruebas.toml`, en el primer puerto libre
  desde el 8096 (o el que indiques con `--puerto`).
- Con `--nombre`, el instalador solo configura el rApanel que indiques con
  `--rapanel`. Cada sitio apunta a su instancia con su propio `RA_CHARGEN_URL`.
- La instancia sin nombre (`rochargen`, puerto 8095) sigue igual.
- Ver todas: `systemctl list-units 'rochargen*'`.

## Publicarlo en tu sitio

El servicio escucha solo en `127.0.0.1:8095`. Para usarlo desde la web,
ponlo detrás del servidor web de tu sitio, en la ruta `/chargen/`:

- **nginx:** `contrib/nginx/rochargen.conf` (incluye un límite de 10
  peticiones por segundo por IP).
- **Apache:** `contrib/apache/rochargen.conf`.

En los dos ejemplos, `/chargen/health` queda cerrado al público: el estado se
consulta desde el propio servidor.

## Configuración

Archivo TOML (ver `contrib/rochargen.toml`) o variables de entorno, que
mandan sobre el archivo:

| Clave | Variable | Por defecto | Qué es |
|---|---|---|---|
| `cliente` | `ROCHARGEN_CLIENTE` | (obligatoria) | Carpeta del cliente con `DATA.INI` |
| `escuchar` | `ROCHARGEN_ESCUCHAR` | `127.0.0.1:8095` | Dirección y puerto |
| `cache_mb` | `ROCHARGEN_CACHE_MB` | `64` | Memoria para imágenes generadas |
| `cache_partes` | `ROCHARGEN_CACHE_PARTES` | `256` | Partes de personajes guardadas en memoria |
| `hilos` | `ROCHARGEN_HILOS` | `0` (uno por núcleo) | Dibujos simultáneos |
| `tiempo_max_s` | `ROCHARGEN_TIEMPO_MAX_S` | `10` | Tiempo máximo por petición |
| `max_escala` | `ROCHARGEN_MAX_ESCALA` | `4` | Escala máxima aceptada (1-8) |
| `max_lado` | `ROCHARGEN_MAX_LADO` | `512` | Lado máximo de `canvas=ANCHOxALTO` |
| `cache_navegador_s` | `ROCHARGEN_CACHE_NAVEGADOR_S` | `86400` | `Cache-Control` de las imágenes |

## Parámetros de `/character`

Todos son opcionales. Un parámetro desconocido, repetido o fuera de rango
responde `400` con el motivo.

| Parámetro | Valores | Qué es (columna de la tabla `char`) |
|---|---|---|
| `job` | ID de clase de rAthena (`0` Novice, `4008` Lord Knight…) | `class` |
| `sex` | `m` / `f` | `sex` de la cuenta |
| `hair`, `hair_color`, `clothes` | números | `hair`, `hair_color`, `clothes_color` |
| `top`, `mid`, `bottom` | IDs de vista | `head_top`, `head_mid`, `head_bottom` |
| `weapon`, `shield`, `robe` | IDs de vista | `weapon`, `shield`, `robe` |
| `action` | `0` parado, `1` caminando, `2` sentado, `3` recogiendo, **`4` en guardia (por defecto)**, `5` atacando… | |
| `dir` | `0`-`7` (`0` = de frente) | |
| `frame` | `0`-`63` | |
| `head` | `0`-`2`: hacia dónde mira la cabeza parado o sentado | |
| `shadow` | `1` (por defecto) / `0` | |
| `view` | `full` (por defecto) / `head`: solo la cabeza, para avatares (parada si no se indica `action`) | |
| `canvas` | `crop` (por defecto), `podium` (180×150, pies alineados) o `ANCHOxALTO` | |
| `scale` | `1`-`4` | |
| `format` | `png` (por defecto), `webp`, `apng`, `gif` | |
| `anim` | `0` / `1`: todos los fotogramas (APNG o GIF) | |

El cliente oculta el arma y el escudo con el personaje parado: por eso la
pose por defecto es en guardia.

Respuestas: `200` con la imagen; `304` si el navegador ya la tiene (`ETag`);
`400` parámetros inválidos; `404` algo que el cliente no tiene (por ejemplo,
un peinado que no existe); `503` si el servicio está ocupado.

## Actualizar

- **El programa:** vuelve a correr `install.sh`, o reemplaza el binario (o la
  imagen) y reinicia (`sudo systemctl restart rochargen`).
- **El cliente del juego (un parche nuevo):** reinicia el servicio después de
  actualizar los GRF. Los GRF se abren al arrancar, y la huella del cliente
  (tamaño y fecha de cada GRF) forma parte del `ETag`: al reiniciar, los
  navegadores reciben las imágenes nuevas.
