# ROChargenRust

Generador de imágenes de personajes de Ragnarok Online, escrito en Rust. Es la
evolución de la idea de **ROChargen**: recibe la apariencia de un personaje
(clase, sexo, peinado, colores, accesorios, arma…) y devuelve una imagen lista
para mostrar en la web, como en los rankings, el perfil o la ficha de la cuenta
de juego de [rApanel](https://github.com/rApanel-dev/rapanel).

> Estado: **en desarrollo (fase 0)**. Todavía no genera imágenes.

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

## Fases

| Fase | Contenido |
|---|---|
| F0 | Repositorio, licencia, estructura y compilación en Docker |
| F1 | Lectores: GRF (0x200 y 0x300), SPR, ACT, PAL, IMF y tablas Lua/LUB |
| F2 | Composición: cuerpo, cabeza, pelo, accesorios, arma, escudo, capa y sombra |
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
