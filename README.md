# docker-tray

Aplicación de bandeja para GNOME que lista los contenedores de Docker en la barra
superior, con **Iniciar**, **Detener** y **Reiniciar**. Es un proceso propio que
publica un `StatusNotifierItem` por DBus: lo dibuja la extensión
`ubuntu-appindicators@ubuntu.com` del sistema, así que no hay código cargado
dentro de `gnome-shell` y se reinicia sin cerrar sesión.

## Qué muestra

- Encabezado: `N corriendo · M en total`.
- Un submenú por contenedor, `glifo  nombre`, ordenados por estado y después por
  nombre (lo que corre primero).
- Dentro de cada submenú: Iniciar / Detener / Reiniciar (deshabilitados según el
  estado) y abajo estado, proyecto de compose, `Status` e imagen.
- `Autoiniciar con la sesión`: checkmark que activa o desactiva la unidad de systemd
  de usuario `docker-tray.service`, o sea que la app vuelva a arrancar sola al
  iniciar sesión. Es el equivalente a `systemctl --user enable|disable
  docker-tray.service`: `enable` no arranca nada ahora (el proceso ya está
  corriendo), sólo deja preparado el próximo inicio. El clic no marca el
  checkmark: corre `systemctl` y el tilde se mueve en el refresco siguiente
  (≤5 s), cuando se lee el estado real. Si el comando falla, el checkmark queda
  como estaba y el error va al journal.
- `Actualizar` al pie. Además refresca solo cada 5 s.

| Glifo | Estado |
| --- | --- |
| `●` | running |
| `↻` | restarting |
| `‖` | paused |
| `○` | created / exited |
| `✕` | dead |
| `◌` | desconocido |

## Instalación

```bash
cargo build --release
install -Dm755 target/release/docker-tray ~/.local/bin/docker-tray
for src in icons/hicolor/*x*/apps/docker-tray.png; do
  install -Dm644 "$src" "$HOME/.local/share/icons/${src#icons/}"
done
gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor
install -Dm644 systemd/docker-tray.service ~/.config/systemd/user/docker-tray.service
systemctl --user daemon-reload
systemctl --user enable --now docker-tray.service
```

Requiere el usuario en el grupo `docker` y la extensión
`ubuntu-appindicators@ubuntu.com` activa (viene con Ubuntu). Logs:

```bash
journalctl --user -u docker-tray -f
```

## Tests

```bash
cargo test          # 14 tests de la lógica pura (parseo, orden, estados, binario, autostart, firma)
```

## Diseño

- `src/docker.rs`: lógica pura sobre el CLI. Parsea `docker ps -a --format
  '{{json .}}'` (un JSON por línea, tolerante a líneas corruptas), clasifica
  estados, ordena y resuelve el binario (`/usr/bin/docker`,
  `/usr/local/bin/docker`, linuxbrew). Sin tray ni DBus → testeable sin sesión.
- `src/main.rs`: `Tray` de `ksni` + refresco cada 5 s.
- `src/autostart.rs`: estado de arranque con la sesión contra `systemctl --user
  enable|disable docker-tray.service`; el parseo de `is-enabled` es puro y se
  testea sin systemd.
- `tools/gen-icons.py`: genera `icons/hicolor/` (16/22/24/32/48/64 px) a partir de
  la geometría del glifo. Se edita ahí, no en los PNG.
- Ejecución con `Command` y argv, nunca con shell: un nombre de contenedor no
  puede inyectar comandos.
- Las acciones corren en un hilo aparte: `docker start` de una VM tarda segundos
  y no debe congelar el menú.

## Dos trampas que costaron tiempo

**Los ids del DBusMenu cambian cuando el menú se reconstruye.** `Handle::update()`
reenvía el layout y `ksni` corre el offset de ids, así que un refresco periódico
incondicional deja al cliente (el shell) con ids viejos: un clic en "Detener"
puede caer en otro ítem. Por eso el bucle sólo llama a `update()` cuando cambia
la *firma* del contenido, y esa firma compara el `Status` sin dígitos para no
re-keyear cada vez que Docker pasa de `Up 1 minute` a `Up 2 minutes`.

**`docker stop` puede tardar 10 s.** Si el PID 1 del contenedor no maneja
SIGTERM (por ejemplo `alpine sleep 600`), Docker espera el timeout y recién ahí
manda SIGKILL. Al probar acciones conviene `docker run --init ...`.

## Notas

- El icono se resuelve por nombre (`docker-tray`) desde
  `~/.local/share/icons/hicolor/<tamaño>/apps/`; si falta, cae a
  `application-x-executable`.
- El icono se publica en 16, 22, 24, 32, 48 y 64 px y el glifo ocupa el ancho
  completo del canvas. La barra escala el pixbuf a la caja que pide (16 px a
  escala 1x), así que cualquier padding interno sale como un icono más chico que
  el de los indicadores vecinos: el dibujo anterior dejaba 9 px de margen arriba
  y abajo y se veía ~30 % más chico.
- Regenerar los iconos: `python3 tools/gen-icons.py` (necesita Pillow).
- Instalar los tamaños nuevos no alcanza: `gtk-update-icon-cache -f -t
  ~/.local/share/icons/hicolor` es obligatorio. Con la caché vieja el tema sigue
  respondiendo 48x48 para cualquier tamaño pedido, así que los tamaños chicos
  nunca se usan. Después hay que reiniciar el servicio para que la barra vuelva a
  resolver el icono.
- `Restart=on-failure` en el unit: si el proceso muere, systemd lo levanta.
