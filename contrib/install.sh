#!/usr/bin/env bash
# ROChargenRust — instalador para Linux x86_64 con systemd.
#
#   curl -fsSLO https://github.com/rApanel-dev/ROChargenRust/releases/latest/download/install.sh
#   sudo bash install.sh
#
# Descarga el binario de la última versión y verifica su sha256, busca la
# carpeta del cliente de Ragnarok Online (la que tiene DATA.INI), escribe
# /etc/rochargen/rochargen.toml, instala el servicio systemd y lo arranca.
# Si encuentra rApanel en el servidor, le agrega RA_CHARGEN_URL.
# Se puede volver a correr para actualizar o reparar: conserva la configuración.
#
# Opciones:
#   --cliente RUTA     carpeta del cliente (con DATA.INI). Si no la indicas,
#                      busca primero en /srv/rochargen/cliente (o
#                      /srv/rochargen/NOMBRE), la carpeta para subir tu cliente
#                      si no usas roBrowser.
#   --nombre NOMBRE    instancia con nombre, para tener varias (una por cliente):
#                      servicio rochargen@NOMBRE y /etc/rochargen/NOMBRE.toml.
#                      Sin --nombre: servicio rochargen y rochargen.toml.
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
CLIENTE=""
NOMBRE=""
RAPANEL=""
SIN_RAPANEL=0
SI=0
BIN=/usr/local/bin/rochargen
CONF_DIR=/etc/rochargen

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
        --cliente) CLIENTE="${2:?}"; shift 2 ;;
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

if [ -n "$NOMBRE" ]; then
    [[ "$NOMBRE" =~ ^[a-z0-9][a-z0-9-]{0,30}$ ]] \
        || falla "$(t 'El nombre solo admite minúsculas, números y guiones (hasta 31).' 'The name only allows lowercase letters, digits and hyphens (up to 31).')"
    SERVICIO="rochargen@$NOMBRE"
    CONF="$CONF_DIR/$NOMBRE.toml"
    UNIDAD_ARCHIVO="rochargen@.service"
else
    SERVICIO="rochargen"
    CONF="$CONF_DIR/rochargen.toml"
    UNIDAD_ARCHIVO="rochargen.service"
fi
UNIT="/etc/systemd/system/$UNIDAD_ARCHIVO"
# Carpeta estándar donde se sube el cliente si no se usa roBrowser.
CLIENTE_ESTANDAR="/srv/rochargen/${NOMBRE:-cliente}"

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
for f in rochargen-linux-x86_64 "$UNIDAD_ARCHIVO" rochargen.toml SHA256SUMS; do
    curl -fsSL --retry 3 -o "$TMP/$f" "$BASE/$f" \
        || falla "$(t "No se pudo descargar $f desde $BASE" "Could not download $f from $BASE")"
done
for f in rochargen-linux-x86_64 "$UNIDAD_ARCHIVO" rochargen.toml; do
    grep -q " \*\{0,1\}$f\$" "$TMP/SHA256SUMS" || falla "$(t "SHA256SUMS no incluye $f" "SHA256SUMS does not list $f")"
done
(cd "$TMP" && sha256sum --quiet --ignore-missing -c SHA256SUMS) \
    || falla "$(t 'La verificación sha256 falló: no se instala nada.' 'sha256 verification failed: nothing was installed.')"
chmod 755 "$TMP/rochargen-linux-x86_64"
NUEVA="$("$TMP/rochargen-linux-x86_64" --version)"
ok "$NUEVA · sha256 OK"

# ── 3. Carpeta del cliente ──────────────────────────────────────────────────
leer_conf() { # $1 = clave; vacío si no hay configuración
    [ -f "$CONF" ] || return 0
    sed -n "s/^$1 *= *\"\{0,1\}\([^\"]*\)\"\{0,1\} *$/\1/p" "$CONF" | head -1
}
EXISTE_CONF=0
[ -f "$CONF" ] && EXISTE_CONF=1

tiene_data_ini() { [ -n "$(find "$1" -maxdepth 1 -iname data.ini -type f 2>/dev/null | head -1)" ]; }

paso "$(t 'Cliente de Ragnarok Online' 'Ragnarok Online client')"
if [ -z "$CLIENTE" ] && [ "$EXISTE_CONF" = 1 ]; then
    CLIENTE="$(leer_conf cliente)"
    [ -n "$CLIENTE" ] && ok "$(t "Se conserva el de la configuración: $CLIENTE" "Keeping the configured one: $CLIENTE")"
fi
if [ -z "$CLIENTE" ]; then
    mapfile -t CANDIDATOS < <(find /var/www /srv /opt /home -maxdepth 6 -iname data.ini -type f \
        -printf '%h\n' 2>/dev/null | sort -u)
    # Primero los del remote-client de roBrowser.
    # Primero la carpeta estándar, después el remote-client de roBrowser.
    mapfile -t CANDIDATOS < <(printf '%s\n' "${CANDIDATOS[@]}" | grep -v '^$' \
        | awk -v e="$CLIENTE_ESTANDAR" '{print ($0 == e ? 0 : (/remote-client/ ? 1 : 2)) "\t" $0}' | sort | cut -f2-)
    if [ "${#CANDIDATOS[@]}" -eq 0 ]; then
        install -d -m 755 "$CLIENTE_ESTANDAR"
        aviso "$(t 'No encontré ningún cliente del juego en este servidor.' 'No game client was found on this server.')"
        printf '  %s\n' \
            "$(t "Sube los datos actualizados de tu cliente (GRF y data/, como los tienen tus jugadores) a:" "Upload your client's up-to-date data (GRFs and data/, as your players have them) to:")" \
            "    $CLIENTE_ESTANDAR" \
            "$(t 'Basta con el DATA.INI, los GRF que nombra y la carpeta data/ si la usas.' 'The DATA.INI, the GRFs it lists and the data/ folder (if you use it) are enough.')" \
            "$(t 'Después vuelve a correr: sudo bash install.sh' 'Then run again: sudo bash install.sh')"
        falla "$(t "Falta el cliente en $CLIENTE_ESTANDAR (se creó la carpeta)." "The client is missing in $CLIENTE_ESTANDAR (the folder was created).")"
    elif [ "${#CANDIDATOS[@]}" -eq 1 ]; then
        CLIENTE="$(preguntar "$(t 'Carpeta del cliente' 'Client folder')" "${CANDIDATOS[0]}")"
    else
        printf '  %s\n' "$(t 'Encontré varias carpetas con DATA.INI:' 'Several folders with DATA.INI were found:')"
        for i in "${!CANDIDATOS[@]}"; do printf '    %d) %s\n' "$((i + 1))" "${CANDIDATOS[$i]}"; done
        n="$(preguntar "$(t 'Número o ruta' 'Number or path')" 1)"
        if [[ "$n" =~ ^[0-9]+$ ]] && [ "$n" -ge 1 ] && [ "$n" -le "${#CANDIDATOS[@]}" ]; then
            CLIENTE="${CANDIDATOS[$((n - 1))]}"
        else
            CLIENTE="$n"
        fi
    fi
fi
[ -n "$CLIENTE" ] || falla "$(t 'Falta la carpeta del cliente: usa --cliente RUTA.' 'Missing client folder: use --cliente PATH.')"
CLIENTE="${CLIENTE%/}"
tiene_data_ini "$CLIENTE" || falla "$(t "$CLIENTE no tiene DATA.INI." "$CLIENTE has no DATA.INI.")"
# El servicio corre con un usuario sin permisos: todo debe ser legible por cualquiera.
NO_LEGIBLES=0
while IFS= read -r f; do
    runuser -u nobody -- test -r "$f" 2>/dev/null || { aviso "$(t "Sin permiso de lectura para todos: $f" "Not world-readable: $f")"; NO_LEGIBLES=1; }
done < <(find "$CLIENTE" -maxdepth 1 \( -iname '*.grf' -o -iname data.ini \) -type f)
[ "$NO_LEGIBLES" = 0 ] && ok "$(t "$CLIENTE (DATA.INI y GRF legibles)" "$CLIENTE (DATA.INI and GRFs readable)")" \
    || aviso "$(t 'Corrige los permisos (archivos 644, carpetas 755) o el servicio no podrá leerlos.' 'Fix the permissions (files 644, folders 755) or the service will not be able to read them.')"

# ── 4. Puerto ────────────────────────────────────────────────────────────────
if [ -z "$PUERTO" ]; then
    ACTUAL="$(leer_conf escuchar)"
    PUERTO="${ACTUAL##*:}"
    if [ -z "$PUERTO" ] && [ -z "$NOMBRE" ]; then
        PUERTO=8095
    elif [ -z "$PUERTO" ]; then
        # Instancia nueva con nombre: el primer puerto libre desde 8096.
        PUERTO=8096
        while command -v ss >/dev/null && ss -ltn "sport = :$PUERTO" | grep -q LISTEN \
            || grep -qs "127.0.0.1:$PUERTO\"" "$CONF_DIR"/*.toml; do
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

# ── 5. Instalar ─────────────────────────────────────────────────────────────
paso "$(t 'Instalando' 'Installing')"
install -m 755 "$TMP/rochargen-linux-x86_64" "$BIN"
ok "$BIN"
install -d -m 755 "$CONF_DIR"
if [ "$EXISTE_CONF" = 1 ]; then
    # Se conserva el archivo; solo se ajustan el cliente y el puerto.
    sed -i -e "s|^cliente *=.*|cliente = \"$CLIENTE\"|" -e "s|^escuchar *=.*|escuchar = \"127.0.0.1:$PUERTO\"|" "$CONF"
    ok "$CONF ($(t 'conservado' 'kept'))"
else
    sed -e "s|^cliente *=.*|cliente = \"$CLIENTE\"|" -e "s|^escuchar *=.*|escuchar = \"127.0.0.1:$PUERTO\"|" \
        "$TMP/rochargen.toml" > "$CONF"
    chmod 644 "$CONF"
    ok "$CONF"
fi
install -m 644 "$TMP/$UNIDAD_ARCHIVO" "$UNIT"
systemctl daemon-reload
systemctl enable --quiet "$SERVICIO"
systemctl restart "$SERVICIO"
ok "$(t "Servicio $SERVICIO habilitado y en marcha" "$SERVICIO service enabled and running")"

# ── 6. Comprobar ────────────────────────────────────────────────────────────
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

# ── 7. rApanel ──────────────────────────────────────────────────────────────
configurar_rapanel() { # $1 = carpeta de rApanel
    local dir="${1%/}" env="${1%/}/.env" dueno tmp
    [ -f "$dir/artisan" ] && [ -f "$env" ] || { aviso "$(t "$dir no parece rApanel." "$dir does not look like rApanel.")"; return; }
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
printf '  %s\n' "$NUEVA" \
    "$(t 'Servicio:' 'Service:') systemctl status $SERVICIO · journalctl -u $SERVICIO" \
    "$(t 'Configuración:' 'Configuration:') $CONF" \
    "$(t 'Prueba:' 'Test:') curl -o prueba.png \"$URL/character?job=4008&hair=5&canvas=podium\""
