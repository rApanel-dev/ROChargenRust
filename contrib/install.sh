#!/usr/bin/env bash
# ROChargenRust — instalador para Linux x86_64 con systemd.
#
#   curl -fsSLO https://github.com/rApanel-dev/ROChargenRust/releases/latest/download/install.sh
#   sudo bash install.sh
#
# Todo queda en UNA carpeta:
#
#   /srv/rochargen/
#   ├── LEEME.txt        qué es cada cosa y los comandos útiles
#   ├── rochargen        el programa
#   ├── rochargen.toml   la configuración
#   └── cliente/         AQUÍ va tu cliente del juego (sus .grf, DATA.INI si tiene, y data/)
#
# Fuera de ella solo quedan el servicio systemd y el acceso directo
# /usr/local/bin/rochargen. Descarga el programa de la última versión y
# verifica su sha256, instala el servicio y lo arranca. Si encuentra rApanel
# en el servidor, le agrega RA_CHARGEN_URL, y si ese rApanel tiene «Archivos
# GRF» (storage/app/grf), ROChargenRust usa esos GRF primero y cliente/ solo
# mientras esa carpeta esté vacía. Se puede volver a correr para
# actualizar o reparar: conserva la configuración, también la clave cliente
# (para cambiarla, --cliente o --rapanel). Una instalación anterior
# (v0.2.x, con /etc/rochargen) se mueve sola a la carpeta nueva.
#
# Opciones:
#   --cliente RUTA     usa un cliente que ya está en otra carpeta (por ejemplo
#                      el de roBrowser): cliente/ queda como enlace a RUTA.
#   --nombre NOMBRE    instancia extra, para tener varias (una por cliente):
#                      carpeta /srv/rochargen-NOMBRE y servicio rochargen@NOMBRE.
#   --puerto N         puerto local (por defecto 8095, o el primero libre
#                      desde 8096 en una instancia con nombre)
#   --version vX.Y.Z   versión a instalar (por defecto, la última)
#   --rapanel RUTA     carpeta de rApanel a configurar (con --nombre, solo se
#                      configura la que se indique)
#   --sin-rapanel      no tocar rApanel
#   --si               responder que sí a todo (sin preguntas)
#
# ROCHARGEN_BASE_URL=URL descarga desde un espejo propio en vez de GitHub.
set -euo pipefail

REPO="rApanel-dev/ROChargenRust"
VERSION="${ROCHARGEN_VERSION:-latest}"
PUERTO=""
CLIENTE_ORIGEN=""
NOMBRE=""
RAPANEL=""
SIN_RAPANEL=0
SI=0
ACCESO=/usr/local/bin/rochargen
VIEJO_CONF_DIR=/etc/rochargen # v0.2.x

case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in es*) L=es ;; *) L=en ;; esac
t() { if [ "$L" = es ]; then printf '%s' "$1"; else printf '%s' "$2"; fi; }
paso()  { printf '\n\033[1;34m==>\033[0m %s\n' "$1"; }
ok()    { printf '  \033[32m✓\033[0m %s\n' "$1"; }
aviso() { printf '  \033[33m!\033[0m %s\n' "$1"; }
falla() { printf '\n\033[31m✗ %s\033[0m\n' "$1" >&2; exit 1; }

# Preguntas: se leen de la terminal aunque el script venga por una tubería.
TTY=""
if [ -r /dev/tty ] && [ -w /dev/tty ]; then TTY=/dev/tty; fi
preguntar() { # $1 = texto, $2 = respuesta por defecto
    local r=""
    if [ "$SI" = 1 ] || [ -z "$TTY" ]; then printf '%s' "$2"; return; fi
    printf '  %s [%s]: ' "$1" "$2" >"$TTY"
    read -r r <"$TTY" || true
    printf '%s' "${r:-$2}"
}
si_o_no() { # $1 = texto; por defecto, sí
    local r
    r="$(preguntar "$1 ($(t 's/n' 'y/n'))" "$(t s y)")"
    case "$r" in [sSyY]*) return 0 ;; *) return 1 ;; esac
}

while [ $# -gt 0 ]; do
    case "$1" in
        --cliente) CLIENTE_ORIGEN="${2:?}"; shift 2 ;;
        --nombre) NOMBRE="${2:?}"; shift 2 ;;
        --puerto) PUERTO="${2:?}"; shift 2 ;;
        --version) VERSION="${2:?}"; shift 2 ;;
        --rapanel) RAPANEL="${2:?}"; shift 2 ;;
        --sin-rapanel) SIN_RAPANEL=1; shift ;;
        --si|--yes) SI=1; shift ;;
        -h|--help) sed -n '2,/^set -euo/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
        *) falla "$(t "Opción desconocida: $1" "Unknown option: $1")" ;;
    esac
done

# Carpeta y servicio de una instancia: $1 = nombre (vacío = la principal).
carpeta_de()  { if [ -n "$1" ]; then printf '/srv/rochargen-%s' "$1"; else printf '/srv/rochargen'; fi; }
servicio_de() { if [ -n "$1" ]; then printf 'rochargen@%s' "$1"; else printf 'rochargen'; fi; }

if [ -n "$NOMBRE" ]; then
    [[ "$NOMBRE" =~ ^[a-z0-9][a-z0-9-]{0,30}$ ]] \
        || falla "$(t 'El nombre solo admite minúsculas, números y guiones (hasta 31).' 'The name only allows lowercase letters, digits and hyphens (up to 31).')"
    UNIDAD_ARCHIVO="rochargen@.service"
else
    UNIDAD_ARCHIVO="rochargen.service"
fi
DIR="$(carpeta_de "$NOMBRE")"
SERVICIO="$(servicio_de "$NOMBRE")"
BIN="$DIR/rochargen"
CONF="$DIR/rochargen.toml"
CLIENTE="$DIR/cliente"

# ── Textos de los LEEME (español e inglés) ──────────────────────────────────
leeme_carpeta() { # $1 = carpeta, $2 = servicio
    cat <<EOF
ROChargenRust — $1
https://github.com/rApanel-dev/ROChargenRust

ESPAÑOL
=======
Esta carpeta es tu generador de figuras de personajes. Todo está aquí:

  rochargen        el programa
  rochargen.toml   la configuración (puerto, caché, límites)
  cliente/         tu cliente del juego: los .grf, DATA.INI y data/
                   (léelo en cliente/LEEME.txt)

Comandos útiles:
  sudo systemctl restart $2      aplicar cambios de configuración
  systemctl status $2            ver si está funcionando
  journalctl -u $2 -n 50         ver los últimos mensajes

Si cambias los GRF (un parche nuevo), no hace falta reiniciar: el servicio
lo nota solo en un minuto (clave recargar_s de rochargen.toml).

Para actualizar ROChargenRust, vuelve a correr el instalador:
  curl -fsSLO https://github.com/rApanel-dev/ROChargenRust/releases/latest/download/install.sh
  sudo bash install.sh$( [ "$2" = rochargen ] || printf ' --nombre %s' "${2#rochargen@}")

ENGLISH
=======
This folder is your character figure generator. Everything is here:

  rochargen        the program
  rochargen.toml   the configuration (port, cache, limits)
  cliente/         your game client: the .grf files, DATA.INI and data/
                   (see cliente/LEEME.txt)

Useful commands:
  sudo systemctl restart $2      apply configuration changes
  systemctl status $2            check that it is running
  journalctl -u $2 -n 50         see the latest messages

If you change the GRF files (a new patch), no restart is needed: the service
notices it by itself within a minute (recargar_s in rochargen.toml).

To update ROChargenRust, run the installer again (commands above).
EOF
}

leeme_cliente() { # $1 = servicio, $2 = carpeta de la instancia
    cat <<EOF
ROChargenRust — cliente/

ESPAÑOL
=======
Sube aquí los archivos de tu cliente de Ragnarok Online, ACTUALIZADOS (los
mismos que tienen tus jugadores después de aplicar tus parches):

  SÍ:  los .grf (data.grf, rdata.grf y los tuyos)
       DATA.INI, si tu cliente lo tiene (los oficiales no lo traen: sin él
       se usan rdata.grf y data.grf)
       la carpeta data/, si tu cliente la usa

  NO hace falta: el .exe, BGM/, System/, AI/, videos ni parches sin
  aplicar (.gpf, .thor).

Si usas rApanel, mejor súbelos a su carpeta «Archivos GRF» (la muestra el
panel en Admin → Archivos GRF): ROChargenRust la usa primero y esta carpeta
solo mientras aquella esté vacía.

Cómo subirlos: desde Windows con WinSCP o FileZilla (SFTP); desde Linux con
scp o rsync. Después:

  sudo chmod -R a+rX $2/cliente

No hace falta reiniciar: el servicio nota los GRF nuevos en un minuto.

ROChargenRust solo LEE estos archivos. Nunca los modifica ni los publica.

ENGLISH
=======
Upload your Ragnarok Online client files here, UP TO DATE (the same files
your players have after applying your patches):

  YES: the .grf files (data.grf, rdata.grf and yours)
       DATA.INI, if your client has one (official clients do not: without
       it, rdata.grf and data.grf are used)
       the data/ folder, if your client uses it

  NOT needed: the .exe, BGM/, System/, AI/, videos or unapplied patches
  (.gpf, .thor).

If you use rApanel, better upload them to its «GRF files» folder (shown in
the panel at Admin → GRF files): ROChargenRust uses it first, and this folder
only while that one is empty.

How to upload: from Windows with WinSCP or FileZilla (SFTP); from Linux with
scp or rsync. Then run the chmod command above. No restart is needed: the
service notices new GRF files within a minute.

ROChargenRust only READS these files. It never changes or publishes them.
EOF
}

# ── 1. Requisitos ────────────────────────────────────────────────────────────
paso "$(t 'Revisando el sistema' 'Checking the system')"
[ "$(id -u)" = 0 ] || falla "$(t 'Ejecútalo como root (sudo bash install.sh).' 'Run it as root (sudo bash install.sh).')"
[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] \
    || falla "$(t 'Solo Linux x86_64. En otra plataforma, compila desde el código (docs/INSTALAR.md).' 'Linux x86_64 only. On other platforms, build from source (docs/INSTALAR.md).')"
command -v systemctl >/dev/null || falla "$(t 'Hace falta systemd. Usa la imagen Docker (docs/INSTALAR.md).' 'systemd is required. Use the Docker image (docs/INSTALAR.md).')"
for c in curl sha256sum; do
    command -v "$c" >/dev/null || falla "$(t "Falta el programa «$c»." "Missing program «$c».")"
done
ok "Linux x86_64 · systemd"

# ── 2. Descargar y verificar ────────────────────────────────────────────────
if [ -n "${ROCHARGEN_BASE_URL:-}" ]; then
    BASE="${ROCHARGEN_BASE_URL%/}" # espejo propio o pruebas
elif [ "$VERSION" = latest ]; then
    BASE="https://github.com/$REPO/releases/latest/download"
else
    BASE="https://github.com/$REPO/releases/download/$VERSION"
fi
paso "$(t "Descargando ROChargenRust ($VERSION)" "Downloading ROChargenRust ($VERSION)")"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
ARCHIVOS=(rochargen-linux-x86_64 rochargen.service rochargen@.service rochargen.toml)
for f in "${ARCHIVOS[@]}" SHA256SUMS; do
    curl -fsSL --retry 3 -o "$TMP/$f" "$BASE/$f" \
        || falla "$(t "No se pudo descargar $f desde $BASE" "Could not download $f from $BASE")"
done
for f in "${ARCHIVOS[@]}"; do
    grep -q " \*\{0,1\}$f\$" "$TMP/SHA256SUMS" || falla "$(t "SHA256SUMS no incluye $f" "SHA256SUMS does not list $f")"
done
(cd "$TMP" && sha256sum --quiet --ignore-missing -c SHA256SUMS) \
    || falla "$(t 'La verificación sha256 falló: no se instala nada.' 'sha256 verification failed: nothing was installed.')"
chmod 755 "$TMP/rochargen-linux-x86_64"
NUEVA="$("$TMP/rochargen-linux-x86_64" --version)"
ok "$NUEVA · sha256 OK"

# ── 3. Mudanza desde la v0.2.x (/etc/rochargen) ─────────────────────────────
# Se mudan TODAS las instancias de una vez: la plantilla rochargen@.service
# nueva ya no sirve para las que sigan en /etc/rochargen.
leer_clave() { # $1 = archivo, $2 = clave
    sed -n "s/^$2 *= *\"\{0,1\}\([^\"]*\)\"\{0,1\} *$/\1/p" "$1" | head -1
}
MUDADAS=()
if compgen -G "$VIEJO_CONF_DIR/*.toml" >/dev/null; then
    paso "$(t 'Mudando la instalación anterior a /srv' 'Moving the previous installation to /srv')"
    RESPALDO="$VIEJO_CONF_DIR.antes-v0.3.0"
    [ -e "$RESPALDO" ] || cp -a "$VIEJO_CONF_DIR" "$RESPALDO"
    ok "$(t "Respaldo: $RESPALDO" "Backup: $RESPALDO")"
    for viejo in "$VIEJO_CONF_DIR"/*.toml; do
        base="$(basename "$viejo" .toml)"
        if [ "$base" = rochargen ]; then n=""; else n="$base"; fi
        d="$(carpeta_de "$n")"
        if [ -f "$d/rochargen.toml" ]; then
            aviso "$(t "$d/rochargen.toml ya existe: no se toca $viejo" "$d/rochargen.toml already exists: $viejo is left alone")"
            continue
        fi
        c_viejo="$(leer_clave "$viejo" cliente)"
        c_viejo="${c_viejo%/}"
        install -d -m 755 "$d"
        if [ -n "$c_viejo" ] && [ "$c_viejo" != "$d/cliente" ] && [ ! -e "$d/cliente" ]; then
            if [ -n "$n" ] && [ "$c_viejo" = "/srv/rochargen/$n" ] && [ -d "$c_viejo" ] && [ ! -L "$c_viejo" ]; then
                mv "$c_viejo" "$d/cliente" # la carpeta estándar vieja de las instancias
                ok "$(t "Cliente movido: $c_viejo → $d/cliente" "Client moved: $c_viejo → $d/cliente")"
            else
                ln -s "$c_viejo" "$d/cliente"
                ok "$(t "$d/cliente → $c_viejo (enlace, no se movió nada)" "$d/cliente → $c_viejo (link, nothing was moved)")"
            fi
        fi
        sed -e 's|^cliente *=.*|cliente = "cliente"|' "$viejo" > "$d/rochargen.toml"
        chmod 644 "$d/rochargen.toml"
        install -m 755 "$TMP/rochargen-linux-x86_64" "$d/rochargen"
        rm -f "$viejo"
        MUDADAS+=("$n")
        ok "$(t "$(servicio_de "$n") → $d" "$(servicio_de "$n") → $d")"
    done
    rmdir "$VIEJO_CONF_DIR" 2>/dev/null || true
fi

# ── 4. Carpeta y cliente ─────────────────────────────────────────────────────
# Un cliente: DATA.INI, o al menos data.grf (los clientes oficiales no traen DATA.INI).
tiene_data_ini() { [ -n "$(find -L "$1" -maxdepth 1 \( -iname data.ini -o -iname data.grf \) -type f 2>/dev/null | head -1)" ]; }

# «Archivos GRF» de rApanel (storage/app/grf, desde rApanel con esa sección):
# si existe, va primera en la lista de carpetas del cliente.
RAPANEL_GRF=""
if [ "$SIN_RAPANEL" = 0 ]; then
    if [ -n "$RAPANEL" ]; then
        [ -d "${RAPANEL%/}/storage/app/grf" ] && RAPANEL_GRF="${RAPANEL%/}/storage/app/grf"
    elif [ -z "$NOMBRE" ]; then
        GRF_ENCONTRADAS=()
        for d in /var/www/*/; do
            [ -f "$d/artisan" ] && grep -q '^RA_SERVER_NAME=' "$d/.env" 2>/dev/null \
                && [ -d "${d}storage/app/grf" ] && GRF_ENCONTRADAS+=("${d}storage/app/grf")
        done
        if [ "${#GRF_ENCONTRADAS[@]}" = 1 ]; then
            RAPANEL_GRF="${GRF_ENCONTRADAS[0]}"
        elif [ "${#GRF_ENCONTRADAS[@]}" -gt 1 ]; then
            aviso "$(t 'Hay varios rApanel con «Archivos GRF»: indica cuál con --rapanel RUTA.' 'Several rApanel installs have «GRF files»: choose one with --rapanel PATH.')"
        fi
    fi
fi
con_cliente_rapanel() { [ -n "$RAPANEL_GRF" ] && tiene_data_ini "$RAPANEL_GRF"; }
if [ -n "$RAPANEL_GRF" ]; then
    CLIENTE_TOML="cliente = [\"$RAPANEL_GRF\", \"cliente\"]"
else
    CLIENTE_TOML='cliente = "cliente"'
fi

paso "$(t "Carpeta $DIR" "Folder $DIR")"
install -d -m 755 "$DIR"
EXISTE_CONF=0
[ -f "$CONF" ] && EXISTE_CONF=1
# Al actualizar, la clave cliente se conserva tal como está (puede apuntar a
# otras carpetas o ser una lista): solo cambia si se pide con --cliente o
# --rapanel.
CONSERVAR_CLIENTE=0
if [ "$EXISTE_CONF" = 1 ] && [ -z "$CLIENTE_ORIGEN" ] && [ -z "$RAPANEL" ] \
    && grep -q '^cliente *=' "$CONF"; then
    CONSERVAR_CLIENTE=1
fi

if [ "$CONSERVAR_CLIENTE" = 1 ]; then
    ok "$(t 'Cliente conservado:' 'Client kept:') $(grep -m1 '^cliente *=' "$CONF")"
elif [ -n "$CLIENTE_ORIGEN" ]; then
    CLIENTE_ORIGEN="${CLIENTE_ORIGEN%/}"
    tiene_data_ini "$CLIENTE_ORIGEN" || falla "$(t "$CLIENTE_ORIGEN no tiene DATA.INI ni data.grf." "$CLIENTE_ORIGEN has no DATA.INI or data.grf.")"
    if [ -L "$CLIENTE" ] || [ ! -e "$CLIENTE" ]; then
        ln -sfn "$CLIENTE_ORIGEN" "$CLIENTE"
    elif [ "$(realpath "$CLIENTE")" != "$(realpath "$CLIENTE_ORIGEN")" ]; then
        falla "$(t "$CLIENTE ya es una carpeta con archivos: muévela o bórrala antes de usar --cliente." "$CLIENTE is already a folder with files: move or delete it before using --cliente.")"
    fi
elif ! tiene_data_ini "$CLIENTE" && con_cliente_rapanel; then
    # Sin cliente propio, pero rApanel tiene los GRF: basta con esos.
    install -d -m 755 "$CLIENTE"
    [ -f "$CLIENTE/LEEME.txt" ] || { leeme_cliente "$SERVICIO" "$DIR" > "$CLIENTE/LEEME.txt"; chmod 644 "$CLIENTE/LEEME.txt"; }
elif ! tiene_data_ini "$CLIENTE"; then
    # Sin cliente propio: ¿hay uno en el servidor (roBrowser primero)?
    mapfile -t CANDIDATOS < <(find /var/www /srv /opt /home -maxdepth 6 \( -iname data.ini -o -iname data.grf \) -type f \
        -not -path '/srv/rochargen*' -printf '%h\n' 2>/dev/null | sort -u \
        | awk '{print (/remote-client/ ? 0 : 1) "\t" $0}' | sort | cut -f2-)
    ELEGIDO=""
    if [ "${#CANDIDATOS[@]}" -gt 0 ] && { [ ! -e "$CLIENTE" ] || [ -L "$CLIENTE" ] || [ -z "$(find "$CLIENTE" -mindepth 1 -maxdepth 1 ! -name LEEME.txt -print -quit 2>/dev/null)" ]; }; then
        printf '  %s\n' "$(t 'Encontré clientes del juego en este servidor:' 'Game clients were found on this server:')"
        for i in "${!CANDIDATOS[@]}"; do printf '    %d) %s\n' "$((i + 1))" "${CANDIDATOS[$i]}"; done
        printf '    0) %s\n' "$(t "Ninguno: subiré mi cliente a $CLIENTE" "None: I will upload my client to $CLIENTE")"
        n="$(preguntar "$(t "¿Cuál uso? (queda como enlace en $CLIENTE)" "Which one? (it becomes a link at $CLIENTE)")" 1)"
        if [[ "$n" =~ ^[0-9]+$ ]] && [ "$n" -ge 1 ] && [ "$n" -le "${#CANDIDATOS[@]}" ]; then
            ELEGIDO="${CANDIDATOS[$((n - 1))]}"
        fi
    fi
    if [ -n "$ELEGIDO" ]; then
        [ -d "$CLIENTE" ] && [ ! -L "$CLIENTE" ] && { rm -f "$CLIENTE/LEEME.txt"; rmdir "$CLIENTE"; }
        ln -sfn "$ELEGIDO" "$CLIENTE"
    else
        install -d -m 755 "$CLIENTE"
        leeme_cliente "$SERVICIO" "$DIR" > "$CLIENTE/LEEME.txt"
        chmod 644 "$CLIENTE/LEEME.txt"
        leeme_carpeta "$DIR" "$SERVICIO" > "$DIR/LEEME.txt"
        chmod 644 "$DIR/LEEME.txt"
        aviso "$(t 'Falta tu cliente del juego.' 'Your game client is missing.')"
        OPCION_RAPANEL=()
        [ -z "$RAPANEL_GRF" ] || OPCION_RAPANEL=(
            "    $RAPANEL_GRF   ($(t 'Archivos GRF de rApanel, recomendado' "rApanel's GRF files, recommended"))"
            "$(t 'o a:' 'or to:')")
        printf '  %s\n' \
            "$(t 'Sube los datos actualizados de tu cliente (como los tienen tus jugadores) a:' "Upload your client's up-to-date data (as your players have it) to:")" \
            "${OPCION_RAPANEL[@]}" \
            "    $CLIENTE" \
            "$(t 'Basta con los .grf, el DATA.INI si tu cliente lo tiene y la carpeta data/ si la usas.' 'The .grf files, the DATA.INI if your client has one and the data/ folder (if you use it) are enough.')" \
            "$(t "Detalle en $CLIENTE/LEEME.txt. Después vuelve a correr: sudo bash install.sh" "Details in $CLIENTE/LEEME.txt. Then run again: sudo bash install.sh")$( [ -z "$NOMBRE" ] || printf ' --nombre %s' "$NOMBRE")"
        falla "$(t "Falta el cliente en $CLIENTE (la carpeta ya está creada)." "The client is missing in $CLIENTE (the folder is ready).")"
    fi
fi
[ "$CONSERVAR_CLIENTE" = 1 ] || tiene_data_ini "$CLIENTE" || con_cliente_rapanel \
    || falla "$(t "$CLIENTE no tiene DATA.INI ni data.grf." "$CLIENTE has no DATA.INI or data.grf.")"
if [ -n "$RAPANEL_GRF" ] && [ "$CONSERVAR_CLIENTE" = 0 ]; then
    if con_cliente_rapanel; then
        ok "$(t "Se usan los Archivos GRF de rApanel: $RAPANEL_GRF" "rApanel's GRF files are used: $RAPANEL_GRF")"
    else
        ok "$(t "Archivos GRF de rApanel vacíos ($RAPANEL_GRF): se usa cliente/ hasta que subas los GRF ahí" "rApanel's GRF files are empty ($RAPANEL_GRF): cliente/ is used until you upload the GRF files there")"
    fi
fi
if [ -L "$CLIENTE" ]; then
    ok "$(t "cliente/ → $(readlink "$CLIENTE") (enlace)" "cliente/ → $(readlink "$CLIENTE") (link)")"
elif [ -d "$CLIENTE" ]; then
    [ -f "$CLIENTE/LEEME.txt" ] || { leeme_cliente "$SERVICIO" "$DIR" > "$CLIENTE/LEEME.txt"; chmod 644 "$CLIENTE/LEEME.txt"; }
fi
# El servicio corre con un usuario sin permisos: todo debe ser legible por cualquiera.
NO_LEGIBLES=0
while IFS= read -r f; do
    runuser -u nobody -- test -r "$f" 2>/dev/null || { aviso "$(t "Sin permiso de lectura para todos: $f" "Not world-readable: $f")"; NO_LEGIBLES=1; }
done < <(find -L "$CLIENTE" ${RAPANEL_GRF:+"$RAPANEL_GRF"} -maxdepth 1 \( -iname '*.grf' -o -iname data.ini \) -type f 2>/dev/null)
[ "$NO_LEGIBLES" = 0 ] && ok "$(t 'GRF (y DATA.INI) legibles' 'GRFs (and DATA.INI) readable')" \
    || aviso "$(t "Corrige los permisos con: sudo chmod -R a+rX" "Fix the permissions with: sudo chmod -R a+rX") $CLIENTE/ $RAPANEL_GRF"

# ── 5. Puerto ────────────────────────────────────────────────────────────────
puerto_usado_en_conf() { grep -qs "127.0.0.1:$1\"" /srv/rochargen*/rochargen.toml; }
if [ -z "$PUERTO" ]; then
    ACTUAL=""
    [ "$EXISTE_CONF" = 1 ] && ACTUAL="$(leer_clave "$CONF" escuchar)"
    PUERTO="${ACTUAL##*:}"
    if [ -z "$PUERTO" ] && [ -z "$NOMBRE" ]; then
        PUERTO=8095
    elif [ -z "$PUERTO" ]; then
        # Instancia nueva con nombre: el primer puerto libre desde 8096.
        PUERTO=8096
        while command -v ss >/dev/null && ss -ltn "sport = :$PUERTO" | grep -q LISTEN \
            || puerto_usado_en_conf "$PUERTO"; do
            PUERTO=$((PUERTO + 1))
        done
    fi
fi
[[ "$PUERTO" =~ ^[0-9]+$ ]] && [ "$PUERTO" -ge 1024 ] && [ "$PUERTO" -le 65535 ] \
    || falla "$(t 'El puerto debe ir de 1024 a 65535.' 'The port must be between 1024 and 65535.')"
if command -v ss >/dev/null && ss -ltn "sport = :$PUERTO" | grep -q LISTEN \
    && ! systemctl is-active --quiet "$SERVICIO"; then
    falla "$(t "El puerto $PUERTO está ocupado: usa --puerto N." "Port $PUERTO is in use: use --puerto N.")"
fi

# ── 6. Instalar ─────────────────────────────────────────────────────────────
paso "$(t 'Instalando' 'Installing')"
install -m 755 "$TMP/rochargen-linux-x86_64" "$BIN"
ok "$BIN"
if [ "$EXISTE_CONF" = 1 ]; then
    # Se conserva el archivo; solo se ajustan el puerto y, si se pidió con
    # --cliente o --rapanel, el cliente.
    [ "$CONSERVAR_CLIENTE" = 1 ] || sed -i -e "s|^cliente *=.*|$CLIENTE_TOML|" "$CONF"
    sed -i -e "s|^escuchar *=.*|escuchar = \"127.0.0.1:$PUERTO\"|" "$CONF"
    ok "$CONF ($(t 'conservado' 'kept'))"
else
    sed -e "s|^cliente *=.*|$CLIENTE_TOML|" -e "s|^escuchar *=.*|escuchar = \"127.0.0.1:$PUERTO\"|" \
        "$TMP/rochargen.toml" > "$CONF"
    chmod 644 "$CONF"
    ok "$CONF"
fi
leeme_carpeta "$DIR" "$SERVICIO" > "$DIR/LEEME.txt"
chmod 644 "$DIR/LEEME.txt"
ok "$DIR/LEEME.txt"
# Acceso directo para la consola: el de la instancia principal (o este, si no hay principal).
if [ -z "$NOMBRE" ] || [ ! -x /srv/rochargen/rochargen ]; then
    ln -sfn "$BIN" "$ACCESO"
    ok "$ACCESO → $BIN"
fi
for u in "$UNIDAD_ARCHIVO" $([ "${#MUDADAS[@]}" -gt 0 ] && printf '%s ' rochargen.service rochargen@.service); do
    install -m 644 "$TMP/$u" "/etc/systemd/system/$u"
done
systemctl daemon-reload
systemctl enable --quiet "$SERVICIO"
systemctl restart "$SERVICIO"
ok "$(t "Servicio $SERVICIO habilitado y en marcha" "$SERVICIO service enabled and running")"
for n in "${MUDADAS[@]}"; do
    s="$(servicio_de "$n")"
    [ "$s" = "$SERVICIO" ] && continue
    d="$(carpeta_de "$n")"
    leeme_carpeta "$d" "$s" > "$d/LEEME.txt"
    if [ -d "$d/cliente" ] && [ ! -L "$d/cliente" ] && [ ! -f "$d/cliente/LEEME.txt" ]; then
        leeme_cliente "$s" "$d" > "$d/cliente/LEEME.txt"
        chmod 644 "$d/cliente/LEEME.txt"
    fi
    systemctl restart "$s" && ok "$(t "$s reiniciado en $(carpeta_de "$n")" "$s restarted in $(carpeta_de "$n")")" \
        || aviso "$(t "$s no arrancó: journalctl -u $s" "$s did not start: journalctl -u $s")"
done

# ── 7. Comprobar ────────────────────────────────────────────────────────────
paso "$(t 'Comprobando' 'Checking')"
URL="http://127.0.0.1:$PUERTO"
SALUD=""
for _ in $(seq 1 30); do
    SALUD="$(curl -fsS --max-time 2 "$URL/health" 2>/dev/null)" && break
    sleep 0.5
done
if [ -z "$SALUD" ]; then
    journalctl -u "$SERVICIO" -n 15 --no-pager >&2 || true
    falla "$(t "El servicio no responde. Revisa: journalctl -u $SERVICIO" "The service is not responding. Check: journalctl -u $SERVICIO")"
fi
ok "$URL/health"
EN_USO="$(printf '%s' "$SALUD" | grep -o '"carpeta":"[^"]*"' | head -1 | cut -d'"' -f4)"
[ -z "$EN_USO" ] || ok "$(t "Cliente en uso: $EN_USO" "Client in use: $EN_USO")"
AVISOS="$(printf '%s' "$SALUD" | sed -n 's/.*"avisos":\[\([^]]*\)\].*/\1/p')"
if [ -n "$AVISOS" ]; then
    aviso "$(t 'Tablas del cliente que no se pudieron leer (esa parte no se dibuja):' 'Client tables that could not be read (that part is not drawn):')"
    printf '%s\n' "$AVISOS" | tr ',' '\n' | sed 's/^ *"//; s/"$//; s/^/      /'
fi
if curl -fsS --max-time 10 -o /dev/null "$URL/character?job=0&hair=1"; then
    ok "$(t 'Figura de prueba generada' 'Test figure generated')"
else
    aviso "$(t 'La figura de prueba falló: revisa que el cliente tenga los sprites del Novice.' 'The test figure failed: check that the client has the Novice sprites.')"
fi

# ── 8. rApanel ──────────────────────────────────────────────────────────────
configurar_rapanel() { # $1 = carpeta de rApanel
    local dir="${1%/}" env="${1%/}/.env" dueno tmp
    [ -f "$dir/artisan" ] && [ -f "$env" ] || { aviso "$(t "$dir no parece rApanel." "$dir does not look like rApanel.")"; return; }
    if grep -q "^RA_CHARGEN_URL=$URL\$" "$env"; then
        ok "$(t "rApanel ($dir) ya usa $URL" "rApanel ($dir) already uses $URL")"
        return 0
    fi
    si_o_no "$(t "¿Activar las figuras en rApanel ($dir)?" "Enable figures in rApanel ($dir)?")" || return 0
    tmp="$(mktemp)"
    if grep -q '^RA_CHARGEN_URL=' "$env"; then
        sed "s|^RA_CHARGEN_URL=.*|RA_CHARGEN_URL=$URL|" "$env" > "$tmp"
    else
        cat "$env" > "$tmp"
        printf '\n# Figuras de personajes — ROChargenRust\nRA_CHARGEN_URL=%s\n' "$URL" >> "$tmp"
    fi
    cat "$tmp" > "$env" # conserva dueño y permisos del .env
    rm -f "$tmp"
    dueno="$(stat -c %U "$dir/artisan")"
    if command -v php >/dev/null; then
        if [ -f "$dir/bootstrap/cache/config.php" ]; then
            (cd "$dir" && runuser -u "$dueno" -- php artisan config:cache >/dev/null)
        else
            (cd "$dir" && runuser -u "$dueno" -- php artisan config:clear >/dev/null)
        fi
    fi
    ok "$(t "rApanel: RA_CHARGEN_URL=$URL" "rApanel: RA_CHARGEN_URL=$URL")"
}

if [ "$SIN_RAPANEL" = 0 ]; then
    paso "rApanel"
    if [ -n "$RAPANEL" ]; then
        configurar_rapanel "$RAPANEL"
    elif [ -n "$NOMBRE" ]; then
        ok "$(t "Instancia con nombre: no se toca ningún rApanel. Usa --rapanel RUTA, o pon RA_CHARGEN_URL=$URL en su .env." "Named instance: no rApanel is changed. Use --rapanel PATH, or set RA_CHARGEN_URL=$URL in its .env.")"
    else
        ENCONTRADOS=0
        for d in /var/www/*/; do
            if [ -f "$d/artisan" ] && grep -q '^RA_SERVER_NAME=' "$d/.env" 2>/dev/null; then
                ENCONTRADOS=1
                configurar_rapanel "$d"
            fi
        done
        [ "$ENCONTRADOS" = 1 ] || ok "$(t "No hay rApanel en /var/www. Otro panel puede usar $URL/character?…" "No rApanel in /var/www. Another panel can use $URL/character?…")"
    fi
fi

paso "$(t 'Listo' 'Done')"
NOTA_RAPANEL=()
[ -z "$RAPANEL_GRF" ] || NOTA_RAPANEL=("$(t 'Primero se usan los Archivos GRF de rApanel:' "rApanel's GRF files are used first:") $RAPANEL_GRF" "")
printf '  %s\n' "$NUEVA" "" \
    "$DIR/" \
    "├── LEEME.txt" \
    "├── rochargen" \
    "├── rochargen.toml" \
    "└── cliente/$( [ -L "$CLIENTE" ] && printf ' → %s' "$(readlink "$CLIENTE")")" "" \
    "${NOTA_RAPANEL[@]}" \
    "$(t 'Servicio:' 'Service:') systemctl status $SERVICIO · journalctl -u $SERVICIO" \
    "$(t 'Prueba:' 'Test:') curl -o prueba.png \"$URL/character?job=4008&hair=5&canvas=podium\""
