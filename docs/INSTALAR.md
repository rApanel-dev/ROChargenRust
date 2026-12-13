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

## Todo en una carpeta

ROChargenRust vive en **una sola carpeta**, siempre la misma:

```
/srv/rochargen/
├── LEEME.txt          qué es cada cosa y los comandos útiles
├── rochargen          el programa
├── rochargen.toml     la configuración
└── cliente/           AQUÍ va tu cliente del juego (sus .grf, DATA.INI y data/)
    └── LEEME.txt      qué subir y qué no
```

Fuera de ella solo quedan el servicio de systemd
(`/etc/systemd/system/rochargen.service`, donde Linux lo exige) y el acceso
directo `/usr/local/bin/rochargen` para usar la consola.

## Lo que necesitas

- Un servidor Linux x86_64 (el programa es estático: corre en cualquier
  distribución).
- **Los archivos de tu cliente** de Ragnarok Online en `/srv/rochargen/cliente`:
  sus GRF (versiones 0x200 y 0x300) y el `DATA.INI` si tu cliente lo tiene
  (los clientes oficiales no lo traen: sin él se usan `rdata.grf` y
  `data.grf`). ROChargenRust **solo los lee**; no
  los publica en la web.
  - **Si usas roBrowser**, ya están en el servidor: el instalador te ofrece
    dejar `cliente/` como **enlace** a la carpeta `remote-client/resources`,
    sin copiar nada.
  - **Si no**, súbelos tú (ver «Subir tu cliente»).
- Si el cliente tiene carpeta `data/` suelta, se lee primero (como el juego)
  y **sin distinguir mayúsculas**, igual que en Windows.
- Las tablas Lua del cliente (`accessoryid.lub`, `weapontable.lub`…) en texto
  o compiladas (bytecode de Lua 5.1, como en los clientes oficiales). Se leen
  sin ejecutar nada. Si alguna no se puede leer, esa parte (por ejemplo, las
  armas) no se dibuja y `/health` lo avisa.

## Subir tu cliente

Tu cliente está en tu PC (o en el instalador que descargan los jugadores).
Sube una copia a:

```
/srv/rochargen/cliente
```

Si la carpeta no existe, el instalador la crea con un `LEEME.txt` que explica
qué subir, te avisa y se detiene hasta que subas el cliente.

**Qué subir:** los archivos de datos de tu cliente **actualizados**, es decir,
los mismos GRF y la misma carpeta `data/` que tienen tus jugadores después de
aplicar todas tus actualizaciones (las que reparte tu *patcher*). Si subes un
cliente viejo, lo que agregaste después (accesorios, peinados, paletas) no
aparecerá en las figuras. No hace falta todo:

- Los GRF (por ejemplo, `data.grf`, `rdata.grf` y los tuyos).
- El `DATA.INI`, si tu cliente lo tiene. Los clientes oficiales no lo traen:
  sin él se usan `rdata.grf` y después `data.grf`.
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

**Con rApanel:** si tu rApanel tiene la sección **Archivos GRF** (Admin →
Archivos GRF), sube los GRF a la carpeta que muestra ahí
(`storage/app/grf/` de rApanel) en vez de a `/srv/rochargen/cliente`. El
instalador la encuentra y la pone primera en `rochargen.toml`; ROChargenRust
la usa apenas tenga un cliente, y `cliente/` solo mientras esté vacía.

**Cuando publiques un parche nuevo:** sube de nuevo los archivos que cambiaron.
No hace falta reiniciar: cada minuto el servicio revisa si cambiaron los GRF y,
cuando terminan de subirse, vuelve a abrir el cliente solo (en el registro
aparece «cliente recargado»). Las figuras se actualizan solas en los
navegadores.

**Versiones:** se leen GRF **0x200** (la más común) y **0x300** (los clientes
oficiales recientes, de más de 4 GB).

Elige **una** de las formas de instalarlo.

## Instalación rápida (recomendada)

Un script que hace todo lo de la opción A: descarga el programa de la última
versión y **verifica su sha256**, arma `/srv/rochargen` (o lo actualiza),
revisa el cliente, instala el servicio systemd, lo arranca y lo prueba. Si
encuentra **rApanel** en `/var/www`, le agrega `RA_CHARGEN_URL` para que las
figuras aparezcan solas.

```bash
curl -fsSLO https://github.com/rApanel-dev/ROChargenRust/releases/latest/download/install.sh
sudo bash install.sh
```

Se puede volver a correr para **actualizar** o reparar: conserva la
configuración. Opciones: `--cliente RUTA` (usar un cliente que ya está en otra
carpeta: `cliente/` queda como enlace), `--nombre NOMBRE` (ver «Varios
clientes en un servidor»), `--puerto N`, `--version vX.Y.Z`, `--rapanel RUTA`,
`--sin-rapanel` y `--si` (sin preguntas). Los mensajes salen en español o en
inglés según el idioma del sistema.

**Si tienes la v0.2.x** (configuración en `/etc/rochargen`): vuelve a correr
el instalador. Mueve **todas** tus instancias a la carpeta nueva, conserva sus
puertos (rApanel no cambia) y deja un respaldo en `/etc/rochargen.antes-v0.3.0`.
Tu cliente no se copia: si estaba en otra carpeta, `cliente/` queda como
enlace a ella.

## Opción A: binario + systemd, paso a paso

Es la forma nativa: sin Docker, con un servicio de systemd que corre con un
usuario efímero sin permisos.

**1. Consigue el programa.** Compílalo con Docker en cualquier equipo (no hace
falta instalar Rust):

```bash
git clone https://github.com/rApanel-dev/ROChargenRust.git
cd ROChargenRust
docker build --target binario --output dist .
# → dist/rochargen
```

**2. Arma la carpeta:**

```bash
sudo install -d -m 755 /srv/rochargen /srv/rochargen/cliente
sudo install -m 755 dist/rochargen /srv/rochargen/rochargen
sudo install -m 644 contrib/rochargen.toml /srv/rochargen/rochargen.toml
sudo ln -sfn /srv/rochargen/rochargen /usr/local/bin/rochargen
rochargen --version
```

**3. Pon tu cliente** en `/srv/rochargen/cliente` (ver «Subir tu cliente»), o
deja la carpeta como enlace al de roBrowser:

```bash
sudo rmdir /srv/rochargen/cliente
sudo ln -s /var/www/robrowser/remote-client/resources /srv/rochargen/cliente
```

En `rochargen.toml`, `cliente = "cliente"` es la carpeta `cliente/` que está
junto al archivo. También acepta una ruta absoluta.

**4. Pruébalo a mano** (Ctrl+C para salir):

```bash
rochargen servir --config /srv/rochargen/rochargen.toml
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

El servicio corre con `DynamicUser`: todo `/srv/rochargen` (programa,
configuración y cliente) debe ser legible por cualquier usuario (archivos 644,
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
servidores de juego), instala una **instancia con nombre** por cliente. Cada
una es **una carpeta igual a la principal**:

```bash
sudo bash install.sh --nombre pruebas --rapanel /var/www/pruebas
```

```
/srv/rochargen-pruebas/
├── LEEME.txt
├── rochargen
├── rochargen.toml
└── cliente/           ← el cliente de ese sitio
```

- La primera vez crea `/srv/rochargen-pruebas/cliente/` y se detiene para que
  subas ese cliente. Si ya está en otra carpeta, usa `--cliente RUTA`.
- Crea el servicio `rochargen@pruebas` (plantilla `rochargen@.service`) en el
  primer puerto libre desde el 8096 (o el que indiques con `--puerto`).
- Con `--nombre`, el instalador solo configura el rApanel que indiques con
  `--rapanel`. Cada sitio apunta a su instancia con su propio `RA_CHARGEN_URL`.
- La instancia principal (`rochargen`, puerto 8095) sigue igual.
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
| `cliente` | `ROCHARGEN_CLIENTE` | (obligatoria) | Carpeta del cliente (sus GRF y, si tiene, `DATA.INI`), o una lista de carpetas: se usa la primera que tenga un cliente (en la variable, separadas por `:`) |
| `escuchar` | `ROCHARGEN_ESCUCHAR` | `127.0.0.1:8095` | Dirección y puerto |
| `cache_mb` | `ROCHARGEN_CACHE_MB` | `64` | Memoria para imágenes generadas |
| `cache_partes` | `ROCHARGEN_CACHE_PARTES` | `256` | Partes de personajes guardadas en memoria |
| `hilos` | `ROCHARGEN_HILOS` | `0` (uno por núcleo) | Dibujos simultáneos |
| `tiempo_max_s` | `ROCHARGEN_TIEMPO_MAX_S` | `10` | Tiempo máximo por petición |
| `max_escala` | `ROCHARGEN_MAX_ESCALA` | `4` | Escala máxima aceptada (1-8) |
| `max_lado` | `ROCHARGEN_MAX_LADO` | `512` | Lado máximo de `canvas=ANCHOxALTO` |
| `cache_navegador_s` | `ROCHARGEN_CACHE_NAVEGADOR_S` | `86400` | `Cache-Control` de las imágenes |
| `recargar_s` | `ROCHARGEN_RECARGAR_S` | `60` | Cada cuántos segundos revisa si cambiaron los GRF (`0` = nunca) |

**Varias carpetas:** con `cliente = ["/var/www/rapanel/storage/app/grf",
"cliente"]` se usa la primera que tenga un cliente (un `DATA.INI`, un
`data.grf` o un `rdata.grf`). Las carpetas **no se mezclan**: se usa una sola.
Una carpeta vacía o que no existe se salta, y `/health` dice cuál se usa y por
qué se saltaron las otras.

**Recarga:** cada `recargar_s` segundos se mira el tamaño y la fecha de los
GRF, del `DATA.INI` y de `data/` en todas las carpetas (no se leen los GRF).
Si cambiaron y en la revisión siguiente siguen igual (la subida terminó), se
abre el cliente nuevo mientras el anterior sigue atendiendo, y se cambia de
golpe. Si el cliente nuevo no abre (un GRF dañado), sigue el anterior y
`/health` lo avisa.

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
| `canvas` | `crop` (por defecto), `podium` (180×150, pies alineados), `ANCHOxALTO` (pies centrados, a un octavo del alto desde abajo) o `ANCHOxALTO@X,Y` (pies en X,Y: más lugar abajo para un personaje caído o a los lados para una montura; p. ej. `290x205@145,155`) | |
| `scale` | `1`-`4` | |
| `format` | `png` (por defecto), `webp`, `apng`, `gif` | |
| `anim` | `0` / `1`: todos los fotogramas (APNG o GIF) | |

El cliente oculta el arma y el escudo con el personaje parado: por eso la
pose por defecto es en guardia.

Respuestas: `200` con la imagen; `304` si el navegador ya la tiene (`ETag`);
`400` parámetros inválidos; `404` algo que el cliente no tiene (por ejemplo,
un peinado que no existe); `503` si el servicio está ocupado.

## Parámetros de `/item`

La imagen de un ítem, tal como está en el cliente (sin recortes ni cambios de
tamaño: los íconos oficiales miden 24×24 y las imágenes grandes 75×100). El
magenta del fondo queda transparente. El PNG sale con paleta (como el BMP del
cliente), sin pérdida y bastante más liviano que uno RGBA.

| Parámetro | Valores | Qué es |
|---|---|---|
| `sprite` | texto, **obligatorio** | `identifiedResourceName` del ítem en el itemInfo (por ejemplo `빨간포션`), en UTF-8 y codificado para la URL |
| `tipo` | `icono` (por defecto) / `grande` | El ícono del inventario (`texture\유저인터페이스\item\`) o la imagen grande de la descripción (`texture\유저인터페이스\collection\`) |
| `scale` | `1`-`4` | |
| `format` | `png` (por defecto), `webp` | |

Solo se leen esas dos carpetas del cliente: el `sprite` no puede tener `\`,
`/`, `:` ni `..`, ni pasar de 100 caracteres. Mayúsculas y minúsculas dan lo
mismo, como en el juego.

Respuestas: `200` con la imagen; `304`; `400` parámetros inválidos; `404` si
el cliente no tiene esa imagen; `500` si el BMP está dañado.

## Parámetros de `/mob`

Un GIF animado del monstruo, de pie (su animación de espera) o caminando, recortado a su
contenido y sin sombra. Los monstruos semitransparentes (fantasmas como
Seyren) salen opacos: el GIF no tiene transparencia parcial. El sprite sale de las tablas del cliente
(`npcidentity.lub` y `jobname.lub`, en texto o compiladas) y se busca en
`data\sprite\몬스터\` y, si no está, en `data\sprite\npc\`.

| Parámetro | Valores | Qué es |
|---|---|---|
| `id` | número, **obligatorio** | ID del monstruo en rAthena (por ejemplo `1002`, Poring) |
| `direccion` | `0`-`7` (por defecto `0`, de frente) | Hacia dónde mira |
| `scale` | `1`-`4` | |
| `accion` | `espera` (por defecto), `caminar` o `auto` | `espera`: de pie, como lo ve el jugador cuando el monstruo está quieto. `caminar`: la animación de caminar. `auto`: camina solo si su espera tiene un único fotograma (el monstruo se vería inmóvil); si no, queda de pie. Si el sprite no tiene animación de caminar, sale de pie |
| `velocidad` | `20`-`1000` | La velocidad del monstruo en rAthena (`WalkSpeed` de `mob_db.yml`, 150 = normal). Al caminar, ajusta la demora de cada fotograma como lo hace el cliente: 300 camina el doble de lento que 150. Sin ella se usa la demora del sprite. En la espera no cuenta |

Respuestas: `200` con el GIF; `304`; `400` parámetros inválidos; `404` si el ID
no está en `jobname.lub` o su sprite no está en el cliente; `422` si el
monstruo es un modelo 3D (`.gr2`: guardianes, Emperium, cofres), que el cliente
dibuja en 3D y no tiene sprite; `500` si el sprite está dañado.

## `/health`

Estado en JSON: `version`, `grf` (los GRF en uso), `avisos` (tablas que no se
pudieron leer, o una recarga que falló), `cache`, y además:

- `cliente`: `carpeta` (la que se usa), `carpetas` (la lista configurada),
  `saltadas` (carpeta y motivo), `huella` (cambia con cada parche),
  `grf_detalle` (nombre, bytes, versión y cantidad de archivos de cada GRF),
  `data_suelta` y `monstruos` (cuántos IDs tienen sprite en `jobname.lub`).
- `recarga`: `cada_s`, `ultima` (segundos Unix de la última recarga) y `error`.

## Actualizar

- **El programa:** vuelve a correr `install.sh`, o reemplaza el binario (o la
  imagen) y reinicia (`sudo systemctl restart rochargen`).
- **El cliente del juego (un parche nuevo):** basta con subir los GRF; el
  servicio los nota en un minuto (`recargar_s`). La huella del cliente (tamaño
  y fecha de cada GRF) forma parte del `ETag`: después de la recarga, los
  navegadores reciben las imágenes nuevas. Con `recargar_s = 0`, reinicia el
  servicio después de actualizar los GRF.
