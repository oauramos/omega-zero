# Plan: Syncthing en Emellie Slot

Rama: `syncthing` (desde `main` en `11f3a7a`). Estado: implementado en la rama (pasos 1 a 5); falta la prueba en la consola (paso 6).

## Objetivo

Sincronizar las partidas entre las consolas y el PC con Syncthing sin que se note: que no alargue el
boot, que no dé tirones en los juegos y que no retrase el apagado.

## Decisiones tomadas

| Tema | Decisión |
|---|---|
| Cuándo sincroniza | En **cualquier menú** (home, estantería, grid de sistemas, Settings…). Nunca con un juego abierto, en reposo ni al apagar |
| Sin Wi-Fi | Pausado |
| Al abrir un juego | Pausado al instante (no se apaga, se congela) |
| Al apagar | Si hay un juego abierto, no sincroniza nada. En cualquier caso se mata sin esperar: el apagado no se alarga |
| Emparejamiento | Desde el navegador del PC: interfaz web en `http://IP-de-la-consola:8384` con usuario y contraseña, solo mientras está en los menús |
| Carpetas | `Saves/` entera y, de `States/`, **solo `resume.state`** (el snapshot que se hace al cerrar un juego), no la galería de states |
| Por defecto | Apagado. Se activa en Settings > Network |
| Versión | Syncthing **v2.2.0** oficial (binarios de GitHub), arm64 para la SP y la CubeXX, arm para la A30 |

## Diseño

### Ciclo de vida del proceso

Lo que hace Syncthing se decide en cada tick del frontend:

```
apagado en Settings            -> Off     (proceso muerto)
sin Wi-Fi / juego / reposo     -> Paused  (SIGSTOP: 0 % de CPU, sin tocar la SD)
en un menú con Wi-Fi           -> Running (SIGCONT, o arranque si no existe)
apagar / reiniciar / handoff   -> muerto con SIGKILL al momento
(DS, ports, PICO-8) / update
```

- **Arranque retrasado:** no arranca antes de ~15 s desde que arranca el frontend, para no competir
  con la carga del menú.
- **Grupo de procesos propio** (`spawn::as_a_daemon`, `setsid`): `syncthing serve` tiene un proceso
  monitor y un hijo, así que las señales van al grupo entero (`kill(-pgid, …)`).
- **Prioridad baja:** `nice 19`, E/S en clase idle (`ioprio_set`), `GOMAXPROCS=1`, `GOGC=50`,
  `GOMEMLIMIT` moderado.
- **SIGKILL al salir:** Syncthing escribe en un archivo temporal y lo renombra, y su base de datos
  aguanta cortes, así que no hay apagado ordenado que esperar. Después del kill, el `sync` que ya
  hace el apagado cierra la tarjeta.
- **Procesos huérfanos:** se guarda un pidfile en `/tmp`. Si el frontend se cae y vuelve a arrancar,
  primero mata el Syncthing viejo antes de lanzar otro.

### Primera vez en una tarjeta

1. `syncthing generate --home <card>/Config/syncthing --gui-user emellie --gui-password -`, con una
   contraseña de 6 dígitos generada como la del SSH, que se pasa por stdin para que no salga en `ps`.
   La contraseña en claro se guarda en `Config/syncthing/emellie.conf` junto con la API key, para que
   el panel pueda mostrarla.
2. Se arranca `syncthing serve` (ver abajo) y, cuando responde, se configura por la API REST
   (cliente HTTP/1.0 mínimo sobre `127.0.0.1:8384`, con cabecera `X-API-Key`):
   - `PATCH /rest/config/options`: global announce off, relays off, NAT off, sin informes de uso,
     sin crash reports y sin auto-upgrade. Solo descubrimiento local (LAN).
   - `PUT /rest/config/folders/emellie-saves` con ruta `<card>/Saves`, `sendreceive`,
     `ignorePerms` (la tarjeta es FAT), watcher activado y versionado simple (keep 5).
   - `PUT /rest/config/folders/emellie-states` con ruta `<card>/States`, igual que la anterior pero
     con keep 2.
   - `DELETE /rest/config/folders/default`, si Syncthing creó una carpeta por defecto.
3. `States/.stignore`:
   ```
   !resume.state
   *
   ```
4. Una marca de "ya configurado" en `Config/syncthing`. Lo que el usuario cambie después en la web
   (por ejemplo, activar el descubrimiento global) no se vuelve a pisar.

IDs de carpeta fijos (`emellie-saves`, `emellie-states`): así cada consola y el PC comparten las
mismas carpetas sin tener que elegirlas a mano.

### Cada arranque

```
syncthing serve --home <card>/Config/syncthing --no-browser --no-restart --no-upgrade \
  --gui-address 0.0.0.0:8384 --log-file <card>/Config/syncthing/syncthing.log \
  --log-max-size 262144 --log-max-old-files 1
```

La API key va por `STGUIAPIKEY`, en el entorno y no en la línea de comandos. Al arrancar se lee
`myID` de `GET /rest/system/status` para el panel.

## Pasos de implementación

### 1. Módulo `crates/omega-zero/src/syncthing.rs`

- Trait `SyncDaemon` (como `SshServer`): `present`, `start`, `pause`, `resume`, `stop`, y los datos
  del panel (contraseña, ID).
- Implementación de dispositivo con un hilo de trabajo para `generate`, la espera del arranque y la
  configuración REST. `pause`/`resume`/`stop` son señales directas desde el hilo principal, al
  instante.
- `SimSync` para el escritorio y los tests (no arranca nada).
- Función pura `want(enabled, online, en_menu) -> Off | Paused | Running`, con tests.
- Tests: transiciones, retraso de arranque, que el `.stignore` y el JSON de carpetas salen bien, y
  que el parseo de `emellie.conf` funciona.

### 2. Integración en `App` (`app.rs`)

- `AppState.syncthing` (línea `syncthing=on|off`, por defecto off) en `omega-store/src/app_state.rs`.
- En `timers()`: `self.syncthing.tick(now, want(...))`. "En menú" significa cualquier fase salvo
  `Inserting`, `Playing`, `Ejecting`, `Polaroids` y `Doze`, y nunca con `shutting_down()`.
  "Online" es `self.online()`.
- `stop()` antes de salir en `poweroff()`, `restart()`, `hand_over()` y `leave_for_update()`.

### 3. Settings > Network

- Nueva fila **SYNCTHING** ON/OFF después de SSH (`Sel::Syncthing`, `Topic::Syncthing`,
  `Outcome::SwitchSyncthing`), visible solo si el binario está en la tarjeta.
- Y sobre la fila abre un panel: **WEB** `IP:8384`, **USER** `emellie`, **PASSWORD**, **ID** (los 7
  primeros caracteres, como los muestra Syncthing) y una nota "Saves and resume states". Sin Wi-Fi,
  el panel dice "Join a Wi-Fi network first." Todo el texto en inglés británico, como el resto de la
  UI.
- Ojo: una fila más deja un hueco menos en la lista de redes a 640x480. Si cambian las imágenes de
  referencia, hay que regenerarlas.

### 4. Empaquetado (`taskfile.yml`)

- `vendor:syncthing`: descarga `syncthing-linux-arm64-v2.2.0.tar.gz` y
  `syncthing-linux-arm-v2.2.0.tar.gz` y verifica su SHA-256 (fijado en el taskfile):
  - arm64: `b318c3e4952685cc339587a5039a704e5f6c74fe39dd734b5623306f83ae4a36`
  - arm: `0a847131e3e4f7667c4b4850c92efd89956252173e6b10a8c214cd1fbf5a02aa`
- `dist:device` → `System/syncthing/syncthing` (arm64). `dist:a30` → `Emellie/System/syncthing/syncthing` (arm).
- Licencia: `System/licenses/syncthing-LICENSE.txt` (MPL-2.0) más la URL del código fuente de la
  versión.
- El zip de la release crece unos 13 MB por plataforma.
- Revisar que `release.yml` no necesite nada más (la dependencia está en el taskfile).

### 5. Tests y build

- Tests en el PC (docker `rust:1-bullseye`, como siempre), incluidos los de la pantalla Network.
- `go-task dist:device` (y `dist:a30` si se quiere probar allí).
- CHANGELOG, sección Unreleased.

### 6. Prueba en la consola (manual, la decide el usuario)

1. Copiar `System/` entera desde `dist-device` a la tarjeta.
2. Settings > Network > SYNCTHING ON. Con Y se ven la IP, la contraseña y el ID.
3. En el PC: abrir `http://IP:8384`, entrar con `emellie` y la contraseña, añadir el PC como
   dispositivo (o la consola desde el Syncthing del PC: aparece sola en la LAN) y aceptar las
   carpetas `emellie-saves` y `emellie-states` en el PC.
4. Comprobar:
   - El boot no tarda más (comparar con `baseos-boot.log` o a ojo).
   - Al abrir un juego, Syncthing queda en estado `T` (parado) en `ps`, o el PC lo ve desconectarse.
   - Al cerrar un juego, el `.srm` y el `resume.state` llegan al PC en segundos.
   - Apagar con un juego abierto no tarda más que antes.
   - Con el Wi-Fi apagado no hay actividad.
   - `Config/syncthing/syncthing.log` sin errores.
5. A30: lo mismo, sabiendo que el Wi-Fi de la A30 aún no se ha probado nunca y que la A30 va justa
   de CPU y RAM.

## Riesgos y cosas a vigilar

- **Conflictos:** si se juega el mismo juego en dos consolas sin sincronizar entre medias, aparecen
  archivos `*.sync-conflict-*`. El versionado simple guarda copias en `.stversions/`.
- **RAM en pausa:** el proceso congelado sigue ocupando unos 30-60 MB. En la SP y la CubeXX (1 GB)
  no importa; en la A30 (512 MB) hay que medirlo. Si molesta, se puede matar en vez de congelar al
  abrir un juego, a costa de un rearranque al volver al menú.
- **SD en FAT:** de ahí `ignorePerms`. La base de datos (SQLite) también vive en la tarjeta.
- **Contraseña web de 6 dígitos:** igual que la del SSH. Solo es accesible en la LAN y mientras está
  en los menús.
- **`Saves/PORTS` y `Saves/PICO8`** también se sincronizan: son los HOME de los ports y de PICO-8 y
  pueden ser grandes si se descargan muchos carts de Splore. Si molesta, se excluyen con un
  `.stignore` en `Saves/`.
- No probado en hardware: nada de esto se ha ejecutado aún en la consola.
