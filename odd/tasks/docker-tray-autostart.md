# docker-tray · opción de arranque con la sesión

Feature pequeña: un ítem en el menú del tray para activar/desactivar que la app
arranque al iniciar la sesión. Fuente de verdad: la unidad systemd que el propio
README instala, sin estado paralelo.

## Specs

- **S1** Requisito del usuario, verbatim: "recuerda que debe tener opcion de
  iniciar al iniciar". Aclarado en esta sesión: la opción es de la **app**
  (arrancar el tray con la sesión), no de los contenedores.
- **S2** El ítem del menú es un checkmark que refleja si la unidad
  `docker-tray.service` (scope usuario) arrancará al iniciar la sesión. Se
  prefiere `MenuItem::Checkmark(CheckmarkItem { .. })` de `ksni` 0.2.2
  (`src/menu.rs:62`, `:240`): el ejemplo del crate alterna un `bool` dentro de
  `activate` y `ksni` reenvía el estado; no llamar a `Handle::update()` a mano.
- **S3** Alternarlo ejecuta `systemctl --user enable|disable docker-tray.service`.
  `enable` no arranca el servicio ahora: el proceso ya está corriendo y lo que se
  configura es el próximo inicio. La llamada no puede bloquear el hilo del DBus:
  va en un `thread::spawn`, igual que `DockerTray::act`.
- **S4** La lectura de estado usa `systemctl --user is-enabled docker-tray.service`
  y se interpreta por texto, no por código de salida: `enabled` y
  `enabled-runtime` significan activo; `disabled`, `masked`, `static`,
  `generated`, `indirect`, `not-found` y salida vacía significan inactivo
  (conservador: sólo lo que `systemctl enable` produce cuenta como activo).
- **S5** Esa lectura entra en `Snapshot::signature()` para que el bucle de
  refresco reconstruya el menú cuando alguien cambia el estado por fuera del
  tray (`systemctl --user disable docker-tray`).
- **S6** El cambio es test-first: primero tests que fallen para el parseo de
  estados de S4 (incluir los siete casos nombrados), después la implementación.
  `cargo test` completo (9 tests existentes + nuevos) tiene que pasar.
- **S7** El README documenta el ítem en la sección "Qué muestra" y aclara que
  apunta a la unidad de systemd.

## Tasks

- **T1** `src/autostart.rs` nuevo (`parse_is_enabled`, `is_enabled`,
  `set_enabled`), `src/main.rs` (campo en `DockerTray`/`Snapshot`, firma, ítem de
  menú, toggle en hilo), `README.md`. Commit: pendiente.

## Log

- **L1** Usuario: "recuerda que debe tener opcion de iniciar al iniciar".
  Elegido en la aclaración: "La app: opción 'Iniciar al iniciar sesión' en el
  menú" (no los contenedores).
