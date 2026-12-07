# Qué cambia este fork

Lo que este fork añade sobre `gamingwithhomie/larp`, fase por fase: qué hace
cada cambio, con qué interruptor se apaga para comparar, cómo se comprobó sin
el juego y qué queda por medir con el juego. Cada fase añade su sección al
terminar; lo que no esté aquí no está hecho.

Regla de lectura: «comprobado» dice qué prueba lo ejercita y dónde corre.
Ningún cambio de rendimiento se ha medido con el título, porque aquí no se
puede ejecutar; la columna «por medir» dice qué línea del log comparar entre
dos ejecuciones de la misma escena, con el interruptor en cada posición.

Dónde se comprueba: hasta la fase 9, «en GitHub» quiere decir GitHub
Actions sobre el adaptador por software, y los números de ejecución que se
citan son historia. **Desde la fase 10 GitHub Actions no se usa** (está
desactivado en el fork y así se queda): se compila y se prueba en los dos
PCs del usuario por sus sesiones remotas (`CLAUDE.md`, «Qué se puede
ejecutar dónde»), en tarjetas reales.

## Estado tras la primera prueba con el juego (6 dic 2026)

Primera sesión real (RTX 5070 Ti Laptop). Medido:

- Tirones de 500 ms o más por rehacer pipelines: 39,9 s en la primera
  sesión, 0,9 s en la segunda (lista de la fase 1: 1.407 de 1.450 primeros
  dibujos encontraron su pipeline hecho). Arranque con caché: 34,9 s.
- La predicción de la fase 5 acertó 12 de 2.510: sin efecto visible aún.
- Imagen: luces y sombras en bloques y pelo aclarado al sol, que el build
  de upstream del usuario no mostraba. Por eso **los dos cambios que tocan
  la imagen quedan apagados por defecto** hasta saber cuál fue:
  `LARP_FMA_LEGACY` (ahora `1` la enciende) y
  `LARP_TEXTURE_DETILE_GPU_MB` (ahora `128` la enciende). Ninguno tenía
  prueba con contenido real; las tablas de las fases 0 y 4 dicen el
  interruptor con su valor antiguo. **La fase 6 quitó `LARP_FMA_LEGACY`
  del todo (era el pelo). Los bloques siguen con los dos apagados: su
  causa no está establecida** (fase 6, con las pruebas que la deciden).
- Sin explicar: un 4 % de frames de 50 a 100 ms sin espera de la capa.
- **Fase 7** (variantes de máscara de quad creadas en el arranque, lista
  semilla): comprobada en la tarjeta del usuario con pruebas, **no con el
  juego**. El primer arranque tras actualizar tarda más, una vez (del
  orden de 3 minutos de menú, estimado); `LARP_PIPELINE_VARIANTS_AHEAD=0`
  lo evita.

- **Fase 8** (medición, sin cambios de comportamiento): las líneas `frame
  costs per frame ...` dicen adónde van los 45-55 ms de las escenas
  cargadas. Comprobadas con pruebas en la tarjeta del usuario, **no con el
  juego**. Para permitir más de 30 fps: `frame_rate = 60`.

- **Fase 9** (7 dic 2026): `main` lleva upstream `v1.2.0` y lo que vino
  detrás, más las partes de su rama `linux-test` que solo actúan bajo Wine
  o en la tarjeta AMD del PC de Linux. **El primer arranque tras
  actualizar traduce y compila todos los shaders de nuevo, en los dos
  PCs, y son horas** (upstream lo impone con esa versión: «Shader Cache
  Impact: FULL»; en Linux se midieron de 2,7 a 5,3 pipelines por segundo
  para 88.000). El build lleva dentro una lista semilla con lo dibujado en
  los dos PCs. `tools/sync-upstream.sh` dice cuánto falta para estar al
  día. La imagen no se ha mirado con este build.

## Estado tras las sesiones con la fusión (7 dic 2026)

- Linux (RX 9060 XT, Series X, 2560x1440 con FSR): mediana de 46,5 fps en
  juego (32,1 en la primera sesión, a 4K), 0,9 s de espera por pipelines
  (12,1 s), ningún shader sin traducir (2). Primer arranque con el traductor
  de upstream 1.2.0: 13 min 29 s.
- **`LARP_PIPELINE_VARIANTS_AHEAD` queda apagado por defecto** (fase 7): de
  las variantes que preparó se usaron 13 de 2.017 en Windows y 2 de 1.998
  en Linux, por 148 y 215 MB conservados y minutos de arranque; las
  variantes que sí se compilaron en juego eran de pipelines que ninguna
  sesión había dibujado. `1` lo enciende.
- Los fps bajan con los draws por frame (51 fps con 1.500, 29 con 8.000;
  «preparing» de 3 a 12 ms): por medir cuánto es de la capa y cuánto del
  host (vkd3d-proton), con los bloques `frame costs` de las escenas cargadas.

## Cómo probar un build

1. Instalar la versión FULL de upstream (trae DLSS, FSR, Agility SDK y los
   lanzadores; este fork no los redistribuye).
2. Extraer encima el `larp-<tag>-windows-UPDATE.zip` de los releases de este
   fork: reemplaza `bin\larp.exe` y `bin\shader-replace\`. El zip
   `-diagnostics-` es el mismo código con logs de nivel debug, para informar
   de un problema.
3. Tras jugar, `larp.exe zip-logs` empaqueta los logs sin el nombre de
   usuario.

Las líneas que resumen una ejecución (la última de cada tipo es la de
toda la ejecución):

- `times between presents over the run: ...`: frames, mediana, percentiles
  99 y 99,9, el más largo, y cuántos frames tardaron 50 ms y 100 ms o más.
- `hitch: a frame began after ... this run: N hitches, S s, by longest
  wait: ...`: cada frame que tardó `LARP_HITCH_MS` (500 ms) o más y qué
  esperaba la capa. Las líneas `hitch:` anteriores nombran cada hilo y su
  espera.
- `title memory's copies over the run, per frame (...)` y las seis que la
  siguen: lo que cuesta por frame reflejar la memoria del título (fase 2).
- `frame costs per frame over the run (...)` y `... over the run's frames
  of 50 ms or longer (...)`, tres líneas cada una: adónde va el tiempo de
  un frame (fase 8).

## Fase 0: banco de pruebas y medición

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| Decodificador de shaders contrastado con LLVM (8.294 candidatos, 146 diferencias aceptadas y anotadas en `crates/larp-shader/tests/llvm_oracle/known.txt`) | ninguno, es una prueba | Linux, en cada push | nada |
| **Quitado en la fase 6** (aclaraba el pelo al sol; no tenía prueba numérica). Era: `v_fma_legacy_f32` y `v_fmac_legacy_f32` se traducen fusionadas, como las nombra LLVM para `gfx1030` (antes: producto y suma por separado) | `LARP_FMA_LEGACY=0` vuelve a lo anterior | la prueba contra LLVM (nombres); el resultado numérico no tiene prueba | diferencias de imagen entre las dos posiciones. Cambia la clave de la caché: los shaders se traducen de nuevo en el primer arranque |
| Línea de tirones con su causa | `LARP_HITCH_MS` (0 la apaga) | compila para Windows; sin prueba de ejecución | que las causas que nombra coincidan con lo que se ve |
| Línea de tiempos de toda la ejecución | ninguno | prueba unitaria (`runtimes.rs`) | nada |
| Build y pruebas en GitHub: Linux, dos builds de Windows en paralelo, pruebas de Windows, release al etiquetar `v*` | — | cada push | — |
| Pruebas que ejecutan shaders traducidos, en GitHub y sin coste: el adaptador por software de Microsoft (paquete Microsoft.Direct3D.WARP 1.0.23, `LARP_WARP_DLL`) sobre Windows Server 2025. Con Windows Server 2022 no alcanza (su D3D12 se queda en shader model 6.5) | `LARP_WARP_DLL` sin definir: se usa el adaptador de Windows | 4 pruebas de `crates/larp-shader/src/emit/buffer_tests.rs` pasan en cada push | — |
| `tools/check-windows.sh`: comprobar desde Linux que el código de Windows compila | — | usado antes de cada push | — |

No se hizo, y por qué:

- Intérprete de referencia de GFX10: escrito por nosotros compartiría los
  errores de comprensión del traductor; lo que sí encontró errores fue una
  fuente independiente (LLVM). No se encontró un intérprete público de esta
  generación; los autores de upstream mencionan uno propio que no está en el
  repositorio (`crates/larp-shader/src/emit/by_hash/code.rs`).
- Las pruebas de `larp-gpu` que necesitan dispositivo no corrían en GitHub
  al cerrar la fase 0: su dispositivo (`crate::host::host()`) no cargaba
  `LARP_WARP_DLL`. La fase 1 lo cambió (ver abajo). No se sabe qué shader
  model da el adaptador propio de Windows Server 2025.
- Título sintético completo: la capa ya se puede manejar sin el juego desde
  sus pruebas (`crate::host::host()`, `crates/larp-gpu/src/list/wait_tests.rs`),
  así que cada fase escribe los escenarios del subsistema que toca en vez de
  un ejecutable falso aparte.

## Fase 1: los tirones propios de la capa en D3D12 (Windows)

Las líneas `hitch:` de la fase 0 nombran qué esperaba la capa cuando un
frame tardó: `PipelineMake` y `PipelineWait` (un pipeline que se crea o se
espera en el primer draw que lo usa), `TextureRead` (el envío lee y pasa a
filas las texturas que el hilo de texturas no alcanzó), `UploadRoom`
(un hilo espera a que un envío se lleve las subidas de búferes) y
`CardWait` (se espera a la tarjeta). Esta fase toca las tres primeras
esperas y deja dicho qué mirar en las otras. Nada de lo que se dibuja
cambia: ningún draw ni dispatch se descarta ni se aplaza.

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| Pipelines gráficos con los que dibujaron las ejecuciones anteriores: cada ejecución los apunta con el tamaño de su blob (`drawn-pipelines.txt` en la caché de pipelines, los de la última ejecución primero); el siguiente arranque crea con los hilos de trabajo, mientras el título está retenido en el menú, los que caben en el presupuesto, y los conserva. Antes se liberaban al crearlos y el primer draw los volvía a crear desde el blob en el hilo del título. Lo que queda fuera de la lista o del presupuesto sigue como antes. La primera ejecución tras actualizar no tiene lista: el efecto empieza en la segunda | `LARP_PIPELINE_KEEP_MB` (512; `0` = no conserva ninguno ni escribe la lista, como antes) | `kept_tests.rs`, en GitHub sobre el adaptador por software: 32 pipelines de un programa de vértices creados por los dos caminos en el dispositivo de la capa. La ráfaga de primeros draws espera por cada uno en el camino anterior y por ninguno de los conservados; lo que recibe el draw se compara campo a campo y es igual. Pruebas puras de la lista (mezcla, archivo, presupuesto). No se comparan píxeles: los dos caminos crean el objeto con la misma función | La línea `pipelines asked for by draws and dispatches this run` (primeros usos que encontraron el pipeline hecho / sin hacer, esperas, sus ms y la más larga, MB conservados) y los segundos de `PipelineMake` y `PipelineWait` en la última línea `hitch:`, con `0` y sin él, en la segunda ejecución de cada uno. También: memoria del proceso (hasta el presupuesto de más) y cuánto dura la retención en el menú (se cargan desde blob hasta ~4.000 pipelines más; upstream midió 102.687 en 43 a 47 s) |
| Texturas que el hilo de texturas no alcanzó a leer antes de un envío: el envío reparte esa lista con hilos lectores propios en vez de leerlas una a una en su hilo. Se siguen leyendo todas antes de que el envío continúe y salen en el mismo orden. Las de más de 16 MB las lee el hilo del envío | `LARP_TEXTURE_READERS` (un cuarto de los procesadores lógicos, 4 como máximo; `1` = solo el hilo del envío, como antes) | `drain_tests.rs`, en GitHub sobre el adaptador por software: una ráfaga de 48 texturas con todos sus niveles (unos 30 MB) sin leer, drenada con 1 lector y con 4; cada subida se compara byte a byte con los niveles de su textura convertidos en la propia prueba | La línea `texture events: submissions read ...` (subidas, MB, drenajes, ms en total, el más largo, cuántas leyeron los lectores) y los segundos de `TextureRead` en la última línea `hitch:`, con `1` y sin él, en la misma zona de streaming |
| Aviso en el log normal cuando el uso de memoria de la tarjeta pasa de su presupuesto y cuando vuelve bajo el objetivo (`card memory: the use passed the budget ...`). El control del presupuesto de `cardmem.rs` no cambia: su cuenta solo salía en el log de nivel debug, así que un log normal tenía los frames largos sin ninguna palabra sobre la tarjeta | ninguno: es una línea | compila para Windows; sin prueba de ejecución (el adaptador por software no tiene presupuesto que superar) | si los tirones con `CardWait` coinciden en el tiempo con esa línea; si es así, `larp run --card-budget` o menos detalle de texturas (`cardmem.rs`) |
| El dispositivo de la capa (`crate::host::host()`) arranca en las pruebas sobre el adaptador por software de `LARP_WARP_DLL`; el build normal no cambia | solo en builds de prueba | en cada push: 3 pruebas que ya existían y estaban sin ejecutar (`every_rebound_stride_table_lives_until_the_list_is_released`, `wait32_mask_on_guest_queues`, `page_boundary_shader_cache_replays_dispatch`) y las 2 nuevas | — |

Que las dos pruebas nuevas fallan cuando el código nuevo está mal se
comprobó una vez, rompiéndolo a propósito en la rama temporal
`phase1-break-check` (devuelta después al código de `main`; se puede
borrar, desde aquí no se pudo): sin avisar a los lectores, la de texturas falla con «the drain
readers read none of 50 bursts» (ejecución 47620332250); sin conservar los
pipelines de la lista, la de pipelines falla con «the workers did not leave
every pipeline made» (ejecución 47621031329). Lo que la de texturas no
puede hacer fallar es un lector que se salte una subida: el envío vuelve a
leer lo que quede sin leer antes de seguir, igual que antes del cambio.

Cómo se escribe una prueba así (para las fases siguientes): marcada
`#[ignore]`, llama a `crate::host::test_adapter()` y luego a
`crate::host::host()`, y su nombre se añade al paso «Tests on the layer's
host device» de `.github/workflows/build.yml`, que es la lista que se
ejecuta de una en una en el PC de Windows (GitHub ya no la ejecuta). Si traduce shaders necesita `crate::shader_replace::open()` (con
`LARP_SHADER_REPLACE=0` en el entorno). `larp_core::logging::init()` hace
que los avisos de la capa salgan en la salida de la prueba. Una prueba que
fija estado global del proceso (la carpeta de la caché de pipelines) va en
un paso propio.

No se hizo, y por qué:

- Conservar vivos todos los pipelines: upstream lo midió, 11,7 GB residentes
  para 95.000 (`pipeline/make.rs`). Por eso la lista y el presupuesto.
- Activar `LARP_PIPELINE_WAIT_MS` por defecto: descarta el draw una vez
  mientras el pipeline se crea; upstream lo deja opcional y aquí no se
  relajan sus reglas de corrección.
- «Hacer del preload parte normal del arranque»: ya lo es. El arranque
  normal crea todos los pipelines de la lista con el título retenido en el
  menú; `LARP_PRELOAD=1` solo sale al terminar.
- Poner un tope de subidas de textura por frame o aplazarlas al frame
  siguiente: una vista mostraría su textura un frame tarde. Cambia lo que
  se dibuja.
- Más hilos de textura del lado de los eventos (hoy uno, `larp-textures`):
  trabajarían durante todo el frame en los mismos núcleos que los hilos del
  título (`host::frame_thread`), y ese intercambio no se puede medir aquí.
  Los lectores del envío solo trabajan mientras un envío ya está esperando.
  (El mensaje del commit dice que no movería ninguna espera; es inexacto:
  dejaría menos sin leer para el envío.) Si `TextureRead` sigue alto con
  los lectores, es lo siguiente que probar, con medida.
- `UploadRoom` (`pieces.rs`, `wait_for_room`): es contrapresión. Cuando
  esperan más de 256 MB de subidas de búferes, el hilo que crea otra espera
  hasta 1 s a que un envío se las lleve. Quitarla o subir el límite deja
  crecer la memoria de subida sin tope y no hay escenario sin el título que
  diga cuánto. Qué mirar: si `UploadRoom` aparece en las líneas `hitch:`,
  con cuántos segundos, y en el build de diagnóstico los contadores de
  esperas y de esperas agotadas de `pieces`.
- Cambiar el reparto del presupuesto de la tarjeta (`cardmem.rs`): se
  revisó contra el fallo que describe (la tarjeta pasa de su presupuesto y
  el sistema mueve el exceso a la memoria del PC). Ya tiene presupuesto,
  objetivo y clases; el único hueco concreto era que el log normal no lo
  decía.
- `ID3D12PipelineLibrary` en lugar de un archivo de blob por pipeline: no se
  evaluó; no se sabe si un driver retiene menos por pipeline cargado así.
- Las pruebas que exigen adaptador de hardware por su propia aserción
  (`readback_write_ranges_on_hardware`,
  `native_windows_compute_blob_dispatch`) no corren en GitHub.

## Fase 2: lo que cuesta reflejar la memoria de la consola

En la consola la memoria del título es la de la tarjeta. Aquí la capa
pregunta qué escribió el título (`watch.rs`: el diario de escrituras del
sistema y guardas de solo lectura sobre las vistas), lleva esos bytes a
copias del lado del PC (`shadow.rs`) y devuelve lo que escriben los shaders
(`copyback.rs`). Esta fase hace visible ese coste en el log normal, deja
las primeras pruebas del diario y de las guardas, y audita los candidatos a
reducirlo. **No cambia ningún camino de copia, de pregunta, de guarda ni de
bloqueo**: ningún candidato se pudo demostrar idéntico sin el título, y el
encargo decía no cambiar en ese caso.

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| Siete líneas `title memory's copies over the run, per frame (N frames): ...` en el log normal, una vez por minuto: sumas de toda la ejecución divididas por sus frames (las últimas de un log son las de la ejecución). Antes, un build normal solo tenía «copies» y «copying back» del último segundo en la línea de fps; el desglose solo existía en el build de diagnóstico (`vmcalls.rs`, `copystat.rs`). Lo que añade a los caminos que cuenta: una suma atómica relajada por contador y dos lecturas de reloj alrededor de cada llamada al sistema, del manejador de las guardas y de las instantáneas; las lecturas en sitio se cuentan en bytes y no se cronometran (`runcopies.rs`) | `LARP_COPY_COSTS` (activo; `0` u `off` no cronometra nada y no dice las líneas) | `runcopies.rs`: prueba unitaria de la aritmética y las unidades de las siete líneas. Las dos pruebas de `watch/journal_tests.rs` comprueban que las preguntas, los guardados, las escrituras que toman las guardas y los bytes leídos se cuentan. Corren en GitHub en cada push, en el paso de pruebas de Windows sin dispositivo | Las líneas mismas (abajo, cómo leerlas). Que contar no cuesta: `times between presents over the run` con `0` y sin él, misma escena |
| Pruebas del diario y de las guardas sin el título (`crates/larp-gpu/src/watch/journal_tests.rs`), las primeras de `watch.rs`: (1) memoria reservada con `MEM_WRITE_WATCH` como la del runtime: una escritura se dice una vez, y bajo una sola pregunta por envío (`ask_once`) las respuestas salen del diario; (2) una vista de una sección como las páginas físicas del runtime: se guarda, se lee en sitio, la escritura del título pasa por el manejador y se dice, la lectura cae al kernel mientras está abierta, y se vuelve a guardar; los bytes se comparan en cada paso | ninguno: son pruebas | GitHub, Windows Server 2025, en cada push (ejecución 47654448714: pasaron las dos) | — |
| Línea de arranque `host device: heaps over existing memory` con `supported=true/false`: lo que responde el adaptador a `D3D12_FEATURE_EXISTING_HEAPS`. Nada lo usa; es el dato que falta del candidato «respaldo directo» (abajo) | ninguno: es una línea | compila para Windows; el adaptador por software responde `true` (sonda, abajo) | el valor en la tarjeta del usuario |

### Cómo leer las líneas y qué atacar después

Todos los tiempos son la suma de todos los hilos dividida por los frames:
no son tiempo de frame, porque los hilos trabajan a la vez. Sirven para
comparar dos ejecuciones y para ver qué partida domina.

1. `calls into the system N taking X ms: write-watch askings A (a ms; R
   refused) about M MB`. X es el tiempo dentro del kernel por frame que
   existe solo por reflejar la memoria. Upstream midió 2.644 preguntas por
   frame antes de `ask_once` (`watch.rs`, 375-450 ms por frame contra
   573-647). Si A sigue en los miles, algo termina la pregunta única antes
   de tiempo o pregunta fuera de ella: mirar el build de diagnóstico con
   `LARP_ASK_WHY=1`. Si R no es casi cero, se pregunta por memoria que no
   es del diario (vistas) antes de que la capa la conozca.
2. `protection changes P (p ms), queries, reads through the kernel, writes
   through it, the runtime's changes of views V (v ms)`. P son los
   `VirtualProtect` de las guardas. Si p domina junto con «writes the
   guards took» de la línea 3, probar `LARP_GUARD_HOT=20` (hoy solo es el
   valor por defecto bajo Wine) y comparar esta línea y los tiempos entre
   presents: es el interruptor que upstream ya tiene para eso, y cambia
   guardas por copias repetidas. V no es de las copias: son los
   `MapViewOfFile3`/`UnmapViewOfFile2` del streaming del título
   (`larp-hle`, `xmem.rs`); si domina, el coste está en el runtime.
3. `title memory read K MB through the kernel and I MB in place; guardings
   of view memory G about M MB, writes the guards took F (f ms in the
   handler)`. K alto frente a I: lecturas que no pudieron hacerse en sitio;
   el porqué lo dice el build de diagnóstico (`reads of title memory
   through the kernel per frame, by why not in place`). F es cada escritura
   del título que entra por el manejador de excepciones; f no incluye el
   camino de la excepción por el sistema, que es la parte mayor y no se
   puede cronometrar desde dentro.
4. `waits, all threads: guards' lock, journal's lock, lock of reads in
   place and mapping changes, reads in place for mapping changes, mapping
   changes for reads in place`. Es la respuesta a «cuánto se espera por
   cada cerrojo». Solo si alguna partida pasa de unos ms por frame merece
   partir ese cerrojo; cuál, lo dice la línea. Las dos últimas son hilos
   del título esperando a la capa y al revés.
5. `copies C MB in c ms; sent up to copies in the card's memory U MB,
   fetched from them D MB; ranges shaders write: snapshots S MB in s ms,
   compared Q MB, put back B MB in b ms`. C y c son los mismos de la línea
   de fps, sobre toda la ejecución. Q mucho mayor que B: se compara mucho
   para devolver poco; es la partida de `copyback.rs`.
6. `of the copies, refreshes of copies that mirror title memory: X MB into
   copies in the PC's memory, Y MB into the PC's side of copies in the
   card's memory, Z MB into copies mapped in the card's memory`. Decide el
   candidato de respaldo directo: solo X se podría dejar de copiar sin
   mover nada de sitio (esas copias ya están en memoria del sistema). Y y Z
   están en la memoria de la tarjeta porque upstream midió que ahí una
   lista pesada pasó de 50,5 a 4,5 ms en la tarjeta (`shadow.rs`);
   quitarles la copia sería devolverlas a la memoria del PC.
7. `submissions: preparing p ms, waiting for the card w ms`. Con qué
   comparar las demás: si las llamadas al sistema y las copias suman una
   fracción pequeña de «preparing», el coste de preparar está en otra
   parte (el trabajo de CPU entre llamadas no lo mide ninguna línea de un
   build normal; el build de diagnóstico tiene `copies per frame` y
   `memory-map calls per frame` por fase y por rango).

### Candidatos auditados

Fuentes de Microsoft: `learn.microsoft.com` no se alcanza desde esta
sesión, así que se leyeron los fuentes de esas páginas en GitHub
(`MicrosoftDocs/sdk-api`, commit `656e9656`, carpetas
`sdk-api-src/content/d3d12` y `memoryapi`) y `d3d12.idl` de
`microsoft/DirectX-Headers` (commit `41d72667`).

**Respaldo directo: que la tarjeta lea la memoria del título sin copia**
(`ID3D12Device3::OpenExistingHeapFromAddress` y `...FromFileMapping`).

- La documentación
  (`nf-d3d12-id3d12device3-openexistingheapfromaddress.md`,
  `ns-d3d12-d3d12_feature_data_existing_heaps.md`): el heap es «a
  special-purpose diagnostic heap in system memory», «wraps the entire
  VirtualAlloc region», y «applications should not make use of this
  feature except for diagnostic purposes. In particular, heaps created
  using this feature only support system-memory heaps with cross-adapter
  properties, which precludes many optimization opportunities».
- Una sonda temporal (commit `e2ea224`, quitada después) lo preguntó al
  adaptador por software en GitHub (ejecución 47654448714, WARP 1.0.23,
  Windows Server 2025):

  | Qué se abrió | Respuesta |
  |---|---|
  | `D3D12_FEATURE_EXISTING_HEAPS` | soportado |
  | reserva de 4 MiB confirmada entera | abierto: heap CUSTOM, WRITE_BACK, memoria del sistema (L0), flags `0x421` (SHARED, SHARED_CROSS_ADAPTER, ALLOW_SHADER_ATOMICS) |
  | la misma con `MEM_WRITE_WATCH` (las reservas del runtime) | abierto, flags `0x621` (añade ALLOW_WRITE_WATCH) |
  | una dirección 1 MiB dentro de la reserva | rechazado (`0x80070057`) |
  | reserva de 8 MiB con solo 4 confirmados | rechazado |
  | `ID3D12Device13::OpenExistingHeapFromAddress1` sobre 1 MiB dentro de una reserva | abierto, 1 MiB (solo está en la cabecera, sin página de documentación) |
  | sección de 4 MiB confirmada (`SEC_COMMIT`, las páginas físicas del runtime) | abierto |
  | sección reservada (`SEC_RESERVE`, el pool de alias) | rechazado |
  | búfer colocado en el heap, sin flags o solo con acceso desordenado | rechazado |
  | búfer colocado con `ALLOW_CROSS_ADAPTER` (también con acceso desordenado) | creado; `Map` devuelve la misma dirección de la reserva: son los mismos bytes |

- Es decir: funciona en el adaptador por software, pero solo como búferes
  entre adaptadores en memoria del sistema, sobre reservas confirmadas
  enteras. Eso es el sitio del que upstream sacó las copias grandes
  midiéndolo: «the BVH skinning list went from 50.5 to 4.5 ms on the card»
  al pasarlas a la memoria de la tarjeta, y 71 ms por frame contra 12 para
  el directorio de páginas de los recorridos (`shadow.rs`, `cards` y las
  ventanas mapeadas).
- Sin resolver, además: el heap del título que se confirma por partes
  (`wcdemand`) no se puede abrir con `Device3`; un recurso reservado sobre
  un heap así no se probó; las escrituras de la tarjeta en esa memoria no
  pasan por el diario ni por las guardas, y hoy la capa decide qué bytes
  de shaders vuelven al título (`copyback.rs`); el título libera y vuelve
  a mapear esa memoria mientras la tarjeta podría leerla.
- Veredicto: no se hace. Lo que decidiría reabrirlo es la línea 6 (cuántos
  MB van a copias que ya están en memoria del sistema) y la línea de
  arranque en la tarjeta real. No hay rastro de que upstream lo probara
  (`git grep` de los dos nombres, vacío; el historial clonado tiene 20
  commits y sus documentos de decisiones no están en el repo).

**Menos llamadas al kernel, o más baratas, para el diario.**

- Ya hecho por upstream y medido: una pregunta por envío (`ask_once`),
  preguntar por delante en un solo tramo (`ask_ahead`, hueco de 8 MiB,
  hasta 1 GiB), y no preguntar por vistas conocidas ni por rangos finales,
  propios de la tarjeta o sin vigilar.
- Leer y reiniciar en dos llamadas no es una opción: «if you use
  ResetWriteWatch, you must ensure that no threads write to the region
  during the interval between the GetWriteWatch and ResetWriteWatch calls.
  Otherwise, there may be written pages that you do not detect»
  (`nf-memoryapi-getwritewatch.md`). La capa ya usa
  `WRITE_WATCH_FLAG_RESET` en la misma llamada.
- Poner las vistas bajo el diario para quitar las guardas: no existe.
  `GetWriteWatch` exige memoria «allocated by the VirtualAlloc function
  using MEM_WRITE_WATCH»; `MapViewOfFile3` no admite ese tipo de reserva
  (`nf-memoryapi-mapviewoffile3.md`: solo `MEM_RESERVE`,
  `MEM_REPLACE_PLACEHOLDER`, `MEM_LARGE_PAGES`), y `MEM_PHYSICAL` va «with
  MEM_RESERVE and no other values» (`nf-memoryapi-virtualalloc.md`).
- No queda un cambio que se pueda demostrar idéntico sin el título.

**Copias dobles o que nadie usa.**

- La recopia tras devolver lo que escribió un shader («some dozens of MB a
  frame»): upstream probó evitarla y costó más («19-31 askings a frame
  over 110-174 MB of view memory», `shadow.rs`, tras `merge_piece`).
- Los refrescos de una copia en un envío se unen en el tramo que los cubre
  (`host.rs`, `Batch`): entre dos rangos leídos puede copiarse una página
  escrita que ninguna lista lee este frame. Cuánto es no se puede saber
  sin el título; el build de diagnóstico lo dice por causa
  (`LARP_ASK_WHY=1`). Por medir antes de tocar.
- Una pieza abierta por delante que resulta no escrita se copia una vez
  más (`watch.rs`, cabecera): mismo caso, conocido y aceptado por upstream.

**Tiempo con los cerrojos tomados.**

- El de las guardas se mantiene durante el `VirtualProtect` del manejador
  y de `guard_view`, y desde que la capa abre un bloque hasta que sus
  bytes están dentro; `watch.rs` (`our_write`) cuenta qué se perdió cuando
  no era así. El del diario, durante `GetWriteWatch`. El de lecturas en
  sitio y cambios de mapeo se toma dos veces por lectura.
- No se partió ninguno: sin el título no hay contención que medir, y un
  cerrojo mal partido aquí es memoria corrupta sin aviso. La línea 4 es la
  medida que faltaba.

No se hizo, y por qué:

- Respaldar búferes con la memoria del título: arriba. Lo que la sonda no
  responde es el rendimiento ni el soporte en un adaptador de hardware.
- Tocar `ask_once`, `ask_ahead` o el momento de las preguntas: cambian qué
  envío ve una escritura; upstream lo midió con el título y aquí no hay
  con qué repetirlo.
- Refrescar por rango en vez de por tramo que los cubre: más preguntas y
  más copias pequeñas a cambio de menos bytes; el signo depende de la
  escena.
- `LARP_GUARD_HOT` activo en Windows: es de upstream y lo dejó apagado
  fuera de Wine. Es lo primero que probar si la línea 2 lo pide.
- Tomar el cerrojo de las guardas una vez por pregunta en `ask_once` en
  lugar de una por rango: ahorro que no se puede medir aquí.
- Cronometrar las lecturas en sitio: una copia de pocos bytes dura menos
  que leer el reloj; se cuentan los bytes.

Sin comprobar:

- El coste del propio contador con el título (se espera nulo; para eso
  está `LARP_COPY_COSTS=0`).
- Qué responde una tarjeta real a `D3D12_FEATURE_EXISTING_HEAPS`, y cuánto
  tardan sus shaders leyendo un búfer así.
- Las pruebas nuevas no usan dispositivo: no ejercitan `shadow.rs` ni
  `copyback.rs` (copias y devolución), que siguen sin prueba propia.

## Fase 3: el DXIL que escribimos, por el conversor que lo lee en Linux

En Windows quien lee los contenedores DXIL de la capa es D3D12. En Linux
los lee `dxil-spirv`, que los convierte a SPIR-V para Vulkan (abajo, «Qué
camino hay hoy»). Un módulo que D3D12 acepta y ese conversor rechaza, o
convierte a SPIR-V que no es válido, es un pipeline que falla solo en
Linux, y hasta ahora nada en el repo lo miraba. Esta fase añade esa
comprobación a GitHub, sin el título. **No cambia nada de `crates/`
fuera de `crates/larp-shader/tests/`**: ningún usuario retraduce shaders
por ella.

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| Prueba `crates/larp-shader/tests/dxil_spirv.rs` (`translations_convert_to_valid_spirv`): traduce programas de consola hechos en la propia prueba y pasa cada traducción por la línea de comandos de `dxil-spirv` con `--validate`, dos veces (búferes como storage buffers y como texel buffers). Falla si aparece un fallo que no está en `tests/dxil_spirv/known.txt`, si una línea de ese archivo deja de fallar, o si traducen menos programas de un opcode que hoy (694) | ninguno: es una prueba. `LARP_DXIL_SPIRV` es la ruta del ejecutable para la prueba (si falta, `dxil-spirv` del PATH); la capa no la lee | Local y en GitHub (job `portable`, abajo los tiempos). Que puede fallar se comprobó rompiéndola aquí: un contenedor truncado da `Failed to parse blob` y la prueba falla nombrando el programa; sin las líneas de `known.txt` falla; con un conversor inexistente lo dice y falla | — |
| Job `portable` de `.github/workflows/build.yml`: construye `dxil-spirv` en el commit `7ce4a2d2` (el que fija vkd3d-proton v3.2 como submódulo) y lo guarda con `actions/cache` por ese commit; las ejecuciones siguientes lo restauran | ninguno | Tiempos del job en GitHub: abajo | — |

### Qué recorre y qué no

No hay archivos del juego, así que el corpus se hace en la prueba. Son
**745 traducciones** (1490 conversiones, cada una validada):

- 694 programas de cómputo de una instrucción: un programa por cada valor
  de opcode de las codificaciones aritméticas (VOP1, VOP2, VOP3, VOP3P,
  VOPC, SOP1, SOP2, SOPC, SOPK; 2235 candidatos), con el marco de
  `emit/buffer_tests.rs`; entran los que el traductor acepta.
- 35 traducciones de 30 programas escritos en ensamblador
  (`tests/dxil_spirv/programs.rs`, ensamblados con `llvm-mc`, la
  herramienta que ya fija `CLAUDE.md`): ramas y bucles de la onda y por
  carril, búferes crudos, estructurados y con formato, atómicos (también
  comparar e intercambiar), memoria del título por dirección (el camino de
  `tests/page_boundaries`), constantes de tabla y de descriptor raíz,
  memoria de grupo entre barreras, imágenes (muestrear, gather, leer,
  medir, escribir, atómicos), vistas y muestreadores tomados de los
  heaps, operaciones entre carriles en ondas de 32 y de 64 (estas,
  traducidas para un host de ondas de 64 y de 32), dos programas de
  vértices y tres de píxeles (interpolación, derivadas, descarte, cara,
  posición, profundidad), cada uno de píxeles también en su variante de
  máscara de quad.
- 16 shaders que el traductor escribe sin programa de consola detrás: el
  de geometría de las listas de rectángulos (`rect_list_gs`) para cada
  programa de vértices con cada uno de píxeles y sin ninguno, y el de
  píxeles de la máscara de quad (`quad_mask_ps`).

Las vinculaciones se le dicen al conversor como las declara `larp-gpu`
en su firma raíz (`pipeline/host.rs`): los datos de usuario como
constantes raíz, las vistas raíz como descriptores raíz, lo demás por los
heaps (`--bindless`). Las dos formas de búfer son las dos que elige
vkd3d-proton según la alineación de storage buffers del dispositivo
(`libs/vkd3d/state.c`, `vkd3d_bindless_state_get_bindless_flags`).

Lo pequeño que es, dicho sin adornos: upstream midió 102.687 pipelines
cargados de la caché del título (fase 1), con programas reales; aquí hay
745 programas de juguete, el mayor de unas decenas de instrucciones. Medido sobre el corpus con `--dump-module`:
aparecen 41 funciones `dx.op` distintas. Nombradas en los fuentes del
emisor y **no alcanzadas** por ningún programa: las cuatro de mesh shader
(`setMeshOutputCounts`, `emitIndices`, `storeVertexOutput`,
`storePrimitiveOutput`), las cuatro de ray query (solo se emiten al
sustituir por hash programas concretos del título, `emit/sites.rs`),
`isHelperLane`, `makeDouble`/`splitDouble`, `primitiveID`,
`waveActiveBit`, `waveActiveOp`, `waveAllTrue`, `waveAnyTrue`. Tampoco hay
ningún programa de mesh ni de las etapas fusionadas: su forma (salidas por
memoria de grupo, SGPR de sistema) solo se conoce por los programas del
título, y uno inventado probaría mi suposición, no el traductor.

Lo que **no** garantiza, aunque pase:

- Que los shaders del título conviertan: solo los de este corpus.
- Que el SPIR-V haga lo mismo que el DXIL: nada se ejecuta. Es válido
  según el SPIRV-Tools que el conversor trae fijado (Vulkan 1.3, con las
  dos reglas que su propia línea de comandos tolera, VUID 08721 y 08722;
  ninguna conversión del corpus las dispara).
- Que vkd3d-proton lo convierta igual: las opciones son las de la línea de
  comandos del conversor, elegidas para parecerse (heaps, demote, producto
  de 8 bits, las dos formas de búfer), no las ~50 que
  `libs/vkd3d-shader/dxil.c` fija por dispositivo y por pipeline.
- Que el driver de Vulkan lo compile, ni nada de rendimiento.

### Qué encontró

- **Del conversor: nada.** Las 1490 conversiones pasan; `known.txt` no
  tiene ninguna entrada del conversor.
- **Del traductor, un defecto, sin arreglar.** Un programa de cómputo cuya
  única lectura de otros carriles es `v_permlane16_b32` o
  `v_permlanex16_b32` salta un `debug_assert!` de `cross_lane`
  (`emit/lower.rs`). La causa: la detección `console_lanes` busca
  «permute» en el nombre, que `ds_bpermute` tiene y `v_permlane*` no, así
  que el programa se traduce sin tamaño de onda declarado y sin renumerar
  hilos, aunque la instrucción elige por carril de consola (el comentario
  unas líneas más abajo sí cuenta `v_permlane16` entre ese código). Un
  build release no tiene la aserción: ahí los dos programas traducen y
  convierten (la prueba lo admite en release). El arreglo sería una
  condición más en esa detección (`|| n.starts_with("v_permlane")`).
  **No se hizo**: cambia lo que se traduce para esos programas y obliga a
  todos los usuarios a retraducir, y sin el título no se puede ejecutar
  ni saber si algún programa suyo es de esa clase (con otra instrucción
  entre carriles en el mismo programa la detección ya acierta). Son las
  dos líneas de `known.txt`. Para decidirlo con el juego hay que saber
  si algún programa suyo usa `v_permlane*` sin otra instrucción entre
  carriles; ninguna línea del log lo dice hoy.

### Por qué la línea de comandos y no la API en C

El conversor ofrece las dos. Se usa el ejecutable: la prueba no enlaza
C++ ni necesita un `build.rs`, el ejecutable ya trae `--validate` con el
SPIRV-Tools del commit fijado (el paquete `spirv-tools` de Ubuntu 24.04
es anterior al SPIR-V que emite), y un fallo se reproduce a mano con el
mismo comando. Lo que se pierde: fijar las opciones exactas de
vkd3d-proton, que solo la API permite. Buscado antes de escribir nada:
`emit/validator.rs` valida con `dxil.dll` solo en Windows y no se
duplica; no existe crate de Rust que convierta DXIL a SPIR-V (naga y
spirv-cross van en otros sentidos); el paquete de Ubuntu no trae
`dxil-spirv`. El código de terceros no entra en el repo: GitHub lo
descarga en el commit fijado.

### Tiempos del job `portable`

- Antes de esta fase: 1 min 8 s con todo por construir (cabecera del
  workflow); con la caché de Rust llena, menos.
- Caché del conversor vacía (ejecución 47659186882, commit `49ac738`):
  2 min 19 s el job entero, de los cuales 1 min 36 s son descargar y
  construir `dxil-spirv` y 4 s compilar y ejecutar la prueba (las 1490
  conversiones). Pasa también en ese caso, como se pedía.
- Caché llena: la ejecución del commit que anota esto, lanzada a mano
  (`workflow_dispatch`, porque un push solo de texto no lanza nada); su
  número y su tiempo están en el informe de entrega de la fase, no aquí,
  para no necesitar otro commit que lo diga.

### Qué camino hay hoy, y por qué no hay backend de Vulkan

Preguntado por el usuario; respondido con lo que está en los repos.

- **Windows.** `larp.exe` crea un dispositivo D3D12 (`D3D12CreateDevice`,
  `crates/larp-gpu/src/host.rs`) y le da el DXIL que escribe
  `larp_shader::emit::translate`. No hay capa intermedia.
- **Linux.** No hay build nativo. La rama `linux-test` de upstream
  (`docs/linux.md`, no está en `main` ni en este fork) lo describe:
  «`larp.exe` compiles on Linux as a Windows `x86_64-pc-windows-msvc`
  binary via `cargo-xwin`, then runs through `umu-launcher` and Steam
  Proton (`vkd3d-proton`)». Es decir, el mismo ejecutable y el mismo
  DXIL; vkd3d-proton implementa D3D12 sobre Vulkan («aims to implement
  the full Direct3D 12 API on top of Vulkan», su README) y convierte cada
  shader con `dxil-spirv`, su submódulo `subprojects/dxil-spirv`
  (`libs/vkd3d-shader/dxil.c`: `dxil_spv_parse_dxil_blob`,
  `dxil_spv_create_converter`, `dxil_spv_converter_run`). En `main` ya
  hay rastro de ese camino: la capa detecta Wine (`wine_get_version`,
  `host.rs`) y cambia tres valores por defecto (`LARP_WORKER_STACK_MB`,
  `LARP_GUARD_HOT`, `LARP_WINE_NO_SPARSE` en
  `docs/environment-variables.md`).
- **Por qué no un backend de Vulkan propio.** `crates/larp-gpu` son unas
  115.000 líneas en 124 archivos, 67 de los cuales usan tipos de D3D12
  directamente; no hay una capa de abstracción que cambiar. El título
  habla D3D12.X y la capa lo lleva a D3D12, casi objeto por objeto; un
  backend de Vulkan sería reescribir aquí lo que vkd3d-proton ya hace, sin
  poder ejecutar el título para comprobarlo (regla 1 de `CLAUDE.md`).
- **Por qué no un segundo emisor (SPIR-V).** El traductor no tiene una
  representación neutra: `emit/lower.rs` (14.756 líneas) escribe DXIL
  directamente. Un segundo emisor duplica lo que hay que verificar contra
  un título que aquí no corre, y bajo vkd3d-proton no serviría: la
  aplicación entrega DXIL por la API de D3D12. Solo tendría sentido junto
  con el backend de arriba.
- No se afirma nada de rendimiento de un camino frente al otro: no se
  midió.

### Ejecutar en lavapipe lo que hoy solo corre en WARP

Evaluado, no hecho. Las pruebas que ejecutan shaders (`larp-gpu`) solo
enlazan en Windows y usan WARP en GitHub. Lo que existe para correrlas
sobre Vulkan por software sin escribir un ejecutor: compilar las pruebas
para `x86_64-pc-windows-msvc` con `cargo-xwin` (como hace `linux-test`),
y ejecutarlas con Wine + los DLL de vkd3d-proton + lavapipe (Mesa). El
build nativo de vkd3d-proton no sirve para esto: su README dice que «is
not intended to be compatible with upstream Wine» y que es «mostly
relevant for development purposes» (sus propias pruebas en `tests/`).
Lo que costaría: un job nuevo con Wine, Mesa y un release de vkd3d-proton,
más una compilación de las pruebas de `larp-gpu` como la de Windows (unos
7 minutos). Sin comprobar, y es lo que decide si vale la pena: que
lavapipe cumpla lo que vkd3d-proton exige (su README: Vulkan 1.3,
1.000.000 de descriptores UpdateAfterBind, `VK_EXT_robustness2`,
`VK_KHR_push_descriptor`) y lo que las pruebas usan (operaciones de onda
con tamaño declarado). Aquí no hay Wine ni Mesa instalados y cada intento
en GitHub cuesta una ejecución entera, así que no es «barato y honesto»
en esta fase.

No se hizo, y por qué:

- Arreglar `console_lanes` para `v_permlane*`: arriba.
- Parchear o configurar el conversor: no hizo falta, no falló.
- Programas de mesh, de etapas fusionadas y de ray query en el corpus:
  arriba; sin el título no hay de dónde sacar su forma.
- Usar la API en C para replicar las opciones de vkd3d-proton: enlazar
  C++ en la prueba y seguir a mano una lista de ~50 opciones que cambia
  con cada versión; la línea de comandos cubre las que cambian el SPIR-V
  de forma gruesa.
- Ejecución en lavapipe: arriba.
- Backend de Vulkan o emisor de SPIR-V: arriba.

Sin comprobar:

- Todo lo que depende del título: que sus programas conviertan, y si
  alguno es de la clase `v_permlane*`.
- Que el commit fijado sea el del Proton que use el usuario: es el que
  fija vkd3d-proton `master` (etiqueta `v3.2`) a 6 de diciembre de 2026;
  Proton Experimental puede llevar otro. Cambiar de commit es cambiar
  `DXIL_SPIRV_COMMIT` en el workflow.
- El comportamiento de cualquier driver de Vulkan con ese SPIR-V.

## Fase 4: el «detile» de las texturas lo hace la tarjeta, no la CPU

Los bytes de textura del título están en el orden de bloques de la consola
(«tiled»). Hasta ahora cada subida de una vista colocada
(`texevents::read_late`) los leía a un búfer del hilo y de ahí los
reordenaba en filas hacia la memoria de subida: dos pasadas de la CPU por
cada byte, la segunda saltando de dirección en dirección, en el hilo de
texturas o, para lo que ese hilo no había alcanzado, en el hilo del envío y
sus lectores (`TextureRead` en las líneas `hitch:`; la fase 1 solo repartió
ese trabajo). Esta fase rehace esa pieza: la CPU copia los bytes una vez,
tal como están, a la memoria de subida, y la tarjeta los reordena con un
pase de cómputo dentro de la misma lista que ya hacía las copias.

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| Subidas de vistas colocadas reordenadas en la tarjeta (`crates/larp-gpu/src/carddetile.rs`, `crates/larp-formats/src/texture/card.rs` y `card.hlsl`): un dispatch por subrecurso escribe las filas en un búfer de la tarjeta con la disposición de los footprints del host, y los `CopyTextureRegion` de la lista toman ese búfer como origen en lugar de la memoria de subida. La textura del host se crea igual que antes y la lista conserva su orden (texturas al estado de copia, copias en el orden de los eventos, texturas al estado de lectura) | `LARP_TEXTURE_DETILE_GPU_MB` (128; `0` u `off` = la CPU reordena todo, como antes). El valor es el máximo de MB de filas que esperan a un envío y el máximo que conservan los búferes de filas en la tarjeta | Linux, en cada push: la misma función en Rust contra `Layout::offset` y `Layout::detile` byte a byte (`card::tests`). GitHub, adaptador por software: `uploads_detiled_on_the_card_are_the_ones_the_cpu_detiles` (abajo, qué cubre) | Los segundos de `TextureRead` en la última línea `hitch:`, la línea `texture events: submissions read ...` (ms de los drenajes) y `times between presents over the run`, con `0` y sin él, misma zona de streaming. La línea nueva `texture events: the card detiled ...` dice cuántas subidas y MB fueron por cada camino y por qué. También: memoria de la tarjeta (hasta 128 MB más en búferes de filas) |
| Línea `texture events: the card detiled N uploads (X MB as the title holds them) in D dispatches; with the switch on the CPU detiled M others (...)`, junto a la de los drenajes | ninguno: es una línea | la prueba de arriba la escribe en la salida de GitHub | — |

### Qué hace el «detile» y qué se llevó a la tarjeta

Respondido desde `crates/larp-formats/src/texture.rs` (que sigue la
addrlib de AMD tal como la trae Mesa, licencia MIT, citada en su cabecera):

- Es una permutación de elementos enteros. Un elemento es un texel de 1 a
  16 bytes o, en los formatos comprimidos por bloques, un bloque de 4x4
  texels de 8 o 16 bytes: ahí se permutan bloques, no texels. La dirección
  de un elemento es el desplazamiento del nivel dentro de su slice, más el
  bloque en que cae por el tamaño del bloque, más los bits de sus
  coordenadas dentro del bloque repartidos a bits fijos del desplazamiento
  (el patrón de 256 bytes de addrlib y, para bloques mayores, bits de y, x
  o de y, x, z por turno).
- Modos que la CPU sabe copiar (`Layout::addressable`): lineal y los modos
  `S` y `D` de bloques de 256 bytes, 4 KiB y 64 KiB, con una muestra. Los
  volúmenes en modo `S` son «thick»: el bloque abarca varias capas de
  profundidad. Los niveles pequeños comparten un bloque (la cola de mips) y
  se direccionan igual con un corrimiento de sus coordenadas. Arrays y
  cubos son slices uno tras otro, cada uno con su cadena de niveles.
- Lo que la CPU **no** sabe copiar tampoco lo hace la tarjeta: los modos
  con XOR de pipe y banco (`_X`, `_T`, los de los render targets y la
  profundidad, que dibuja el host) y MSAA. De un formato con plano de
  stencil las subidas llevan solo el primer plano; se dejaron en la CPU.
- No existía ninguna prueba de `detile`. La función de la CPU es la
  referencia: el shader es esa función y se compara con ella.

El pase (`card.hlsl`, 99 líneas): un hilo por cada palabra de 32 bits de
las filas de salida; cada hilo calcula la dirección de su elemento con 17
constantes (`Layout::card_pass`; como mucho 8 bits de coordenada por eje,
cada uno a un bit por debajo del 16, así que caben en un nibble cada uno) y
copia la palabra. Los elementos de 1 y 2 bytes se juntan de 4 en 4 o de 2
en 2 por palabra.

### Cómo llega a la textura, y por qué por un búfer

- La lista del drenaje ya copiaba a la textura con `CopyTextureRegion`
  desde un búfer (la memoria de subida). La documentación
  (`nf-d3d12-id3d12graphicscommandlist-copytextureregion.md` de
  `MicrosoftDocs/sdk-api`): «Both the source and the destination may
  reference texture data located within either a buffer resource or a
  texture resource». El pase escribe en un búfer de la tarjeta con la misma
  disposición de footprints y la copia cambia solo de origen.
- No se escribe directamente en la textura: habría que crearla con acceso
  desordenado (otra textura que la del camino de la CPU, y los formatos por
  bloques no lo admiten). Por el búfer, un solo shader sirve a todos los
  formatos y la textura del host es exactamente la de antes. No se
  comprobó en la documentación qué formatos admiten acceso desordenado: la
  ruta elegida no depende de ello.
- Estados: el búfer de filas se crea en el estado común
  (`Host::uav_buffer`, el que ya existía) y la lista lo mueve con barreras
  de transición explícitas (común, acceso desordenado, origen de copia,
  común), como la lista ya mueve sus texturas. La memoria de subida se lee
  desde el shader en el estado en que se crea un heap de subida
  («required starting state for an upload heap»,
  `ne-d3d12-d3d12_resource_states.md`).
- Shaders: como los demás pases propios de la capa (`indirect.rs`, la
  comparación de copias de `host.rs`, `mvfg.rs`, `sharpen.rs`): fuente HLSL
  compilada con `D3DCompile` (cs_5_1) en el primer uso
  (`crate::host::compile`), con búferes estructurados de palabras en
  descriptores raíz, que es lo que también compila vkd3d-shader bajo Wine
  (`indirect.rs` lo explica). `dxc` y `bin/shader-replace` son solo para
  los shaders de sustitución del título.
- Dueños: el pipeline se crea una vez, en el primer hilo que lee una
  subida. El búfer de filas es del drenaje hasta que su envío termina
  (`retire`, como la memoria de subida) y luego se guarda para otro
  drenaje; de los guardados se sueltan los más pequeños cuando pasan del
  valor del interruptor.

### Qué demuestra la prueba, exactamente

`uploads_detiled_on_the_card_are_the_ones_the_cpu_detiles`
(`crates/larp-gpu/src/texevents/card_tests.rs`), en GitHub sobre el
adaptador por software, en cada push: 546 texturas por cada camino (CPU y
tarjeta, con bytes distintos), subidas por la lista del drenaje de verdad
(`Host::texture_drain`), y cada textura del host leída de vuelta y
comparada byte a byte, fila a fila, con `detile_into` de la CPU.

| Dimensión | Modos | Elementos | Formas |
|---|---|---|---|
| 2D, arrays y las 6 caras de un cubo | lineal, 256B_S, 256B_D, 4KB_S, 4KB_D, 64KB_S, 64KB_D | texel de 1, 2, 4, 8 y 16 bytes (R8, R8G8, RGBA8, RGBA16F, RGBA32F); bloque de 8 y 16 (BC1, BC3) | 1x1; 5x3 (menor que un bloque); 37x19 y 300x180 con todos sus niveles (tamaños impares, cola de mips, mayor que un bloque de 64 KiB); 64x64 con niveles; array de 3; 6 slices de 40x40; vista desde el nivel 2 de 256x256. Para BC, el nivel superior en múltiplos de 4 (4x4, 8x12, 36x20) |
| 3D | lineal, 4KB_S y 64KB_S (thick) | los mismos siete | 4x4x4; 33x17x9 y 64x32x40 con niveles; 20x20x3 |
| 1D | los siete modos | texel de 1 a 16 bytes | 77 con niveles; 1 |

Esa tabla es `carddetile::PROVEN` y `ELEMENTS`: la prueba la recorre
entera y el código solo manda a la tarjeta lo que está en ella. **Activo
por defecto para todo lo de la tabla.** Va a la CPU, automáticamente y
contado por causa en la línea nueva: formatos con plano de stencil, 1D
comprimido por bloques (el host no tiene esa textura con la que comparar),
lo que pase del límite de MB por envío, y todo si el pipeline no se pudo
crear. En la práctica el título no debería tener subidas de las dos
primeras clases; la línea dirá si las hay.

Además la prueba se mide a sí misma: un dispatch con dos constantes
intercambiadas tiene que dejar una textura distinta de la de la CPU, y si
no, falla. Y la prueba de Linux compara la función en Rust con la CPU en
4.431 subrecursos de todos los modos.

Lo que la prueba **no** demuestra:

- Nada de rendimiento. El adaptador por software no dice nada del coste en
  una tarjeta real, y aquí no hay título.
- Que un driver real (NVIDIA, AMD, Intel, vkd3d-proton) ejecute el shader
  igual: es aritmética entera de 32 bits sin nada exótico, pero solo se
  ejecutó en WARP 1.0.23.
- Texturas mayores de 300x180 o 64x32x40: la función es la misma, los
  tamaños grandes solo se recorrieron en la prueba de Linux hasta esos
  mismos tamaños.

### Qué se espera, sin número

Por subida, la CPU pasa de leer y luego reordenar (con escrituras
dispersas a la memoria de subida) a una sola copia seguida. Cuánto baja
`TextureRead` depende de qué parte del tiempo era el reordenado y cuál la
lectura de la memoria del título, que sigue igual; no se midió. A cambio la
tarjeta hace un dispatch por subrecurso y una copia más dentro de su
memoria, y guarda hasta 128 MB de búferes de filas. Si los frames empeoran
con el interruptor activo (tarjeta al límite de memoria, `card memory: the
use passed the budget`), probar `LARP_TEXTURE_DETILE_GPU_MB=32` o `0`.

No se hizo, y por qué:

- **Los niveles en streaming bajo handles (`mips.rs`)**, que es por donde
  entran los mips que el título carga de disco: su reordenado sigue en la
  CPU. No corre en el hilo del envío (lo hace el hilo que recibe los
  últimos bytes de la lectura, o el que coloca una textura ya cargada),
  así que no es `TextureRead`. No se puede
  cambiar con la misma pieza sin tocar tres cosas que leen los bytes ya
  reordenados de la memoria de subida: el hash por pieza de las texturas
  conservadas (`LARP_KEPT_CHECK`), la imagen del nivel 0 que lee la CPU del
  título (`cpu_read`) y las imágenes de nivel que se sirven «from upload
  memory». Además sus lecturas llegan por trozos con el layout recolocado
  (`relocated`). Es el siguiente candidato si la línea de mips del build de
  diagnóstico (`detiled ... MB`) pesa; necesita su propia prueba.
- Las subidas a objetos de textura del título y los planos de vídeo
  (`texevents::feed_made`): reordenan en el hilo del evento del título y
  alimentan varias copias del host a la vez; camino distinto, sin tocar.
- `larp-hle` (`xg.rs`, `dstorage.rs`): son las llamadas del propio título
  a la librería de layouts, que escriben en memoria del título; ahí el
  resultado lo lee la CPU del título, no la tarjeta.
- `streamed.rs`: no reordena, solo lo nombra en un comentario.
- Escribir directamente en la textura con acceso desordenado para ahorrar
  la copia de búfer a textura: arriba.
- Un solo dispatch por subida en vez de uno por subrecurso: los niveles
  pequeños cuestan un dispatch cada uno; juntarlos pide una tabla por
  subida y una búsqueda por hilo. Sin medida que lo justifique.
- Consultar los detilers de otros emuladores: sus repositorios no se
  alcanzan desde esta sesión, y la función que hacía falta ya estaba en el
  repo (addrlib, MIT) con su implementación de CPU como referencia.
- Una prueba de ruptura en una rama aparte, como en la fase 1: no se
  pueden borrar ramas del fork desde aquí. La sustituye la comprobación de
  las constantes intercambiadas dentro de la misma prueba.

Sin comprobar:

- Rendimiento con el título, en cualquier tarjeta.
- Drivers reales y vkd3d-proton (bajo Wine `D3DCompile` es vkd3d-shader:
  si no compila el shader, la capa lo dice una vez y la CPU reordena todo,
  contado como «no pipeline»).
- El build de diagnóstico: ahí la subida sigue pasando por el búfer del
  hilo para poder calcular su hash (dos copias en vez de una); sus tiempos
  no son los del build normal.
- Un upload que no consigue búfer de filas en la tarjeta se queda sin
  copia (contado, «expected 0»), igual que ya pasaba al que no conseguía
  memoria de subida; no hay forma de provocarlo en la prueba.

## Fase 5: los pipelines que se vuelven a crear en mitad del juego

La primera sesión con el juego (primera ejecución de una instalación nueva,
RTX 5070 Ti Laptop de 12 GB, 24 hilos, 32 GB, 18 hilos de trabajo) midió:

- 26 tirones (frames de 500 ms o más) en 5 minutos, 45,4 s en total; por
  la espera más larga: `PipelineMake` 39,9 s, ninguna espera de la capa
  2,4 s, `CardWait` 1,7 s, `LineWait` 1,4 s. El frame más largo, 5,7 s (la
  entrada al mundo, 7 hilos en `PipelineMake` a la vez).
- `pipelines asked for by draws and dispatches this run`: 1.632 primeras
  peticiones de pipelines gráficos, ninguna lo encontró creado; 1.754
  peticiones esperaron o crearon el suyo, 67.742 ms en total, la más larga
  1.979 ms. Son unos 41 ms por pipeline vuelto a crear, donde el
  comentario de `pipeline/make.rs` esperaba «milisegundos» (la cifra de
  upstream: 102.687 creados desde sus blobs en 43-47 s con los hilos de
  trabajo).
- La cola de pipelines llevaba 3 s vacía cuando empezaron: no era
  competencia con el calentamiento del menú.
- El log normal no decía si esas creaciones cargaron un blob o compilaron:
  el desglose existía solo en nivel debug.
- La lista de la fase 1 no pudo actuar: era la primera ejecución.

Por qué pasa: upstream crea los ~95.000 pipelines del título en el menú,
guarda su blob en disco y los libera (conservarlos todos son 11,7 GB). El
primer draw con cada uno lo vuelve a crear desde el blob **en el hilo del
título que graba ese draw**, y el frame espera.

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| Línea `pipelines made by the title's threads in play ...` en el log de todos los builds, junto a la de peticiones: de los pipelines que creó un hilo del título con el juego ya en marcha, cuántos se cargaron con el blob de su entrada en disco, cuántos con un blob que aún estaba en la cola del escritor, cuántos se compilaron por no haber entrada, por rechazar el host el blob (con el código) o por estar dañada la entrada; de cada clase la cuenta, el total y el más largo. Y de ese tiempo: lectura de las entradas, la llamada de creación del host, `GetCachedBlob`, las root signatures, las traducciones y el resto (trabajo de la capa: el plan de enlaces y los hashes de los nombres). Lo que añade a cada creación: cuatro lecturas de reloj y unas sumas en una variable del hilo | ninguno: es una línea | compila para Windows; la prueba de abajo la escribe en la salida de GitHub con los números del adaptador por software | la línea entera de la siguiente sesión: dice por qué son 41 ms |
| La línea de arranque de la lista de la fase 1 (`pipelines: of N graphics pipelines the draws of earlier runs asked for ...`) dice además cuántos pipelines de la lista no cupieron en el presupuesto y cuántos MB de blobs son | ninguno | compila; la aritmética es la de `created::drawn_within`, que ya tenía prueba | ese número, para decidir `LARP_PIPELINE_KEEP_MB` |
| Pipelines creados por adelantado (`pipeline/make.rs`, `predict`): cuando un draw pide por primera vez un pipeline gráfico, los hilos de trabajo vuelven a crear desde sus blobs los pipelines liberados que se espera que pidan los draws siguientes, y los guardan aparte; el draw que llega se lo lleva sin esperar. Los que nadie pide se quedan dentro de un espacio acotado y se liberan los más antiguos para hacer sitio a los nuevos | `LARP_PIPELINE_AHEAD` (**apagado desde la fase 6**; `1` lo enciende. Apagado = como antes: solo crea el hilo cuyo draw pide). También apagado con `LARP_PIPELINE_KEEP_MB=0` o `LARP_PIPELINE_BLOBS=0` | GitHub, adaptador por software, en cada push: `released_pipelines_made_ahead_are_the_ones_first_draws_make_and_stay_within_their_room` (abajo), y dos pruebas unitarias del orden de la cola y del interruptor | la línea `pipelines made ahead of their first draw this run ...` y los segundos de `PipelineMake` en las líneas `hitch:`, con el interruptor en cada posición y la misma ruta |

### Qué se predice, y por qué eso

Lo primero que se evaluó fue no predecir: si los pipelines de un frame se
conocieran antes de ejecutarlo, se mandarían todos a la vez a los hilos de
trabajo y el frame esperaría al conjunto. **No se puede**: el título enlaza
un pipeline (`list.rs`, `set_pipeline`) en el mismo hilo y en el mismo
momento en que graba el draw que lo usa (`draw.rs`), y la capa graba los
comandos del host ahí mismo, así que el siguiente pipeline de un hilo no
se conoce hasta que ese hilo ha esperado por el anterior. Adelantar la
petición al enlace no gana nada por lo mismo. Las rachas de 0,6 a 4,4 s en
un solo hilo son eso: una cadena de pipelines nuevos, uno tras otro.

Lo que el título sí dice antes de dibujar son sus creaciones: crea todas
las permutaciones de cada material (`pipeline/created.rs`), una tras otra.
De ahí dos predictores, los dos activos y contados por separado porque
ninguna ejecución dice todavía cuál acierta:

- **Orden de creación**: los 4 creados antes y los 4 después del pipeline
  pedido, en el orden de creación de esta ejecución o, si el título aún no
  lo ha creado, en el de la lista de ejecuciones anteriores.
- **Shader compartido**: los que comparten con él un shader (el de vértices
  o mesh, o el de píxel), si ese shader tiene 12 pipelines como mucho. Un
  shader con más (un píxel de solo profundidad, un mesh de todos los
  materiales) no dice nada de cuál viene después.

Como mucho 30 por petición. Todos los números (4, 12, 64, 512, uno de cada
ocho) son valores de partida sin medir: se ajustan con la línea de abajo.

### Qué límites tiene

- **Memoria**: un solo presupuesto, `LARP_PIPELINE_KEEP_MB` (512). Con el
  interruptor activo la lista de la fase 1 toma como mucho siete octavos
  (448 MB) y lo creado por adelantado y sin pedir ocupa lo que la lista
  deje (64 MB como mínimo; todo, en una primera ejecución sin lista),
  contado por los bytes de sus blobs. Al pasarse se liberan los más
  antiguos sin pedir. Un pipeline que un draw ya pidió se conserva toda la
  ejecución, como antes de esta fase (eso no lo cambia nadie aquí).
- **CPU**: los hilos de trabajo siguen como upstream los deja en juego:
  los de fuera del menú (`default_workers_for`; los extra del menú,
  `while_held`, ya se han ido) y con prioridad por debajo de la normal.
  No se encolan más de 64 a la vez (lo que no cabe se cuenta), y nada
  mientras el título está retenido en el menú.
- **Un predictor que no acierta se apaga solo**: cuando se han liberado
  512 de sus pipelines sin que nadie los pidiera y menos de uno de cada
  ocho de los creados fue pedido, deja de usarse y lo dice una vez
  (`pipelines made ahead: no more of those ...`).
- No cuentan como «en cola»: ni la barra de progreso ni el watchdog del
  título cambian.
- Sin blobs (`LARP_PIPELINE_BLOBS=0`) cada uno sería una compilación entera
  por una apuesta: apagado.

### Qué demuestra la prueba

Sobre el dispositivo de la capa, 24 pipelines (6 shaders por 4 estados) por
«arranque», creados y liberados como los deja el menú:

1. Interruptor apagado: nada se coloca ni se predice; los 24 primeros
   draws crean o esperan el suyo. Se guarda lo que recibe cada draw.
2. Interruptor activo: el primer draw sigue creando el suyo; los hilos de
   trabajo crean los 4 vecinos y los 3 del mismo shader (contados por
   predictor, exactos). Sus primeros draws los encuentran: ninguna espera,
   ninguno creado por el hilo que pide, y lo que recibe cada uno es igual
   a lo del paso 1. El resto de los 24, en el estado en que los pille
   (guardado aparte, creándose, en cola, sin predecir): igual también, y
   al final no queda ninguno guardado aparte.
3. Sin pedir: otro arranque, 7 creados por adelantado que nadie pide; se
   reduce el espacio a la mitad y se provocan otros 7: lo guardado queda
   dentro del espacio, los liberados más los guardados suman los creados,
   y cada liberado queda como lo dejó el menú y su draw lo crea como
   antes.

Pasó a la primera en GitHub (ejecución 47675120688, commit `d21d3ae`,
los cuatro jobs en verde). Sus líneas en esa salida: 18 creados por
adelantado por orden de creación (5 encontrados, 11 liberados sin pedir) y
25 por shader (13 encontrados, 6 liberados); los blobs del adaptador por
software pesan tan poco que los MB salen como 0.

Lo que **no** demuestra: que los predictores acierten con el título, ni
nada de tiempos. Que el objeto del host se libera lo garantiza el dueño
único en Rust (sale del `Pending` y se suelta); no se comprobó el contador
de referencias de D3D12.

### Qué mandar de la siguiente sesión

Las últimas apariciones de estas líneas (se repiten como mucho cada 20 s,
la última es la de toda la ejecución):

1. `pipelines asked for by draws and dispatches this run: ...` (la de
   siempre): primeras peticiones que encontraron el suyo creado y no, y
   los ms esperados.
2. `pipelines made by the title's threads in play ...` (5 renglones): son
   los **fallos**, cuántos y sus ms, y dónde se fue el tiempo. Si domina
   «loaded with the blob of an entry on disk» con `the host's creation
   calls`, los 41 ms son el driver cargando el blob y solo sirve sacarlo
   del hilo del título (este cambio) o conservar más (el presupuesto). Si
   domina «compiled, ...», los blobs no estaban o se rechazaron, y el
   código de rechazo dice por qué. Si domina `reading entries`, es el
   disco (o el antivirus).
3. `pipelines made ahead of their first draw this run ...` (4 renglones):
   por predictor, `queued`, `made by a worker and kept aside`, `found by
   their first ask` (**aciertos**), `first asks that found a worker making
   theirs` (aciertos a medias: esperaron menos), `let go unasked for the
   room` con sus MB (**desperdicio**), y lo guardado sin pedir ahora.
   Aciertos entre creados es la tasa de cada predictor.
4. La última `hitch: ... this run:` y `times between presents over the
   run`.
5. Del arranque de una segunda ejecución: `pipelines: of N graphics
   pipelines the draws of earlier runs asked for ...; the other M did not
   fit, X MB of blobs`.

### El presupuesto (`LARP_PIPELINE_KEEP_MB`) se queda en 512

No se sube ni se hace depender de la memoria del PC: no hay con qué
justificarlo. El único dato del código es el de upstream (un pipeline vivo
retiene más o menos los bytes de su blob: 11,7 GB para 95.000, 123 KB de
media), y con él 512 MB son unos 4.000 pipelines; la primera sesión pidió
1.632 en 5 minutos, que por esa media caben (unos 200 MB), pero los de
mesh pueden pesar más que la media y no se sabe cuánto. El proceso estaba
en 21,7 GB privados en un PC de 32. El número que decide es el del punto 5
de arriba: si «did not fit» es 0, subirlo no cambia nada.

### La lista de pipelines dibujados se guarda durante la ejecución

Se comprobó: no solo al salir. Cada pipeline pedido marca la lista como
pendiente (`created::note_drawn`), `created::waiting()` lo ve, y el barrido
del host pide un guardado como mucho cada 20 s (`blobs::save_soon`), que
reescribe `drawn-pipelines.txt` entero con un renombrado. Si el proceso
muere se pierden como mucho los últimos 20 s. No hizo falta tocarlo.

No se hizo, y por qué:

- Mandar a la vez todos los pipelines de un frame, sin predecir: arriba,
  el título no los dice antes.
- Aplazar el draw hasta que su pipeline esté: el encargo lo prohíbe, y
  cambiaría el orden de lo grabado.
- Predecir con lo que dibujaron ejecuciones anteriores en ese sitio: la
  lista de la fase 1 ya crea y conserva esos desde el menú; lo que queda
  fuera es lo que no cabe, y eso lo decide el presupuesto, no un predictor.
- Subir o adaptar el presupuesto: arriba.
- Subir la prioridad o el número de los hilos de trabajo en juego: compiten
  con los hilos del título y no se puede medir aquí.
- Cronometrar cada paso de `HostPipeline::new` (plan de enlaces, hashes de
  los nombres): son CPU de la capa sin llamadas al sistema; salen juntos
  como «the rest». Si ese resto resulta grande, lo siguiente es no
  recalcular en cada recreación el hash del DXIL (hoy se copia y se
  resume entero para el nombre del blob).
- `ID3D12PipelineLibrary`: sigue sin evaluar (fase 1).

Sin comprobar:

- Todo con el título: la tasa de acierto, el efecto en los tirones, el
  coste de CPU de lo creado en vano, y si 64 MB bastan cuando la lista
  llena su parte.
- Con el interruptor activo y una lista que antes llenaba los 512 MB, la
  lista conserva 64 MB menos que en la fase 1.
- Drivers reales y vkd3d-proton: solo se ejecutó en WARP.
- El build de diagnóstico compila; sus líneas extra no se ejecutaron.

## Fase 6: los bloques en luces y sombras, y los pipelines que aún se compilan jugando

Tras las sesiones del usuario con el juego (RTX 5070 Ti Laptop, build de
`6b3098c`) quedaban dos problemas. Esta fase busca la causa de cada uno en
el código, en el historial y en los logs y carpetas del PC del usuario
(leídos por la sesión de Claude Code de ese PC), sin lanzar el título.

### Problema 1: luces y sombras en bloques cuadrados

**La causa no está establecida.** Lo que sigue es lo que se descartó con
datos del PC del usuario (leídos por su sesión de Windows, sin lanzar el
juego), lo que queda, y las pruebas que lo deciden, cada una una sola
acción.

Lo que se comparó: la instalación de upstream que el usuario ve bien
(`v1.1.6`, su `BUILD.txt` dice `main c048b3a`; log `Larp\logs\play.log.err`)
contra el fork (log `LarpFork\logs\larp-seriess-kbm-20261206-132730.log`,
exe de `6b3098c`, con los dos cambios de imagen ya apagados).

Descartado, con su evidencia:

- **El salto del shader de sombras `191ecaed66eea3b1` en drivers NVIDIA
  616-620** (`skip_nvidia_shadow_oom`, la regresión «blocky shadows» #1201
  de upstream). Era la candidata de la primera mitad de esta fase, y no es:
  el driver del usuario es **621.47** (`nvidia-smi`), fuera del rango, y los
  dos logs tienen la misma línea `shader replaced hash="191ecaed66eea3b1"
  ... blake3=d58e48652a41cc63`. Ninguno tiene `shader replacement skipped`.
  Los dos commits de upstream que se trajeron por ella (`f41cf45`,
  `56d48d4`) se quedan: con este driver no cambian nada (la sustitución
  `-O3` de siempre) y son lo que upstream publica.
- **Los otros shaders de sustitución.** Los `.dxil` comunes a las dos
  carpetas son idénticos byte a byte, y cada log tiene una línea `shader
  replaced` por cada archivo utilizable (85 y 86). Ningún programa deja de
  traducirse en ninguno de los dos (`does not translate`, `not used`,
  `refused`: 0 líneas de shaders).
- **El traductor.** `git diff c048b3a HEAD -- crates/larp-shader/src` es
  solo el cargador de WARP de una prueba.
- **Draws tirados o vistas rechazadas**, que es lo que upstream pide mirar
  para este síntoma (`docs/troubleshooting-and-crashes.md`, «Pixelated /
  Blocky Shadows»): `dropped per frame: 0` en todas las líneas de los dos
  logs; los WARN de vistas (`title slots past 606782 read a null slot`,
  `unordered buffer view: the host would refuse it, left null`) son los
  mismos en los dos. El fork no tiene ningún WARN ni ERROR que el oficial
  no tenga; el oficial tiene 42 ERROR de `regions` y el fork 1.
- **El modo de pantalla del lanzador** (`LARP_DISPLAY_MODE=borderless`):
  solo cambia el estilo de la ventana tras crear la swap chain
  (`host.rs`, `WM_APP_BORDERLESS`); la swap chain es de 3840x2160 en los
  dos. La única diferencia que deja en el log es `tearing=false` (la swap
  chain es mayor que el panel) contra `tearing=true`.
- **Nuestras fases, leyendo el diff contra el `main` de upstream que se
  mezcló** (`git diff 278e5ce^2 HEAD -- crates/larp-gpu/src`): en
  `watch.rs`, `shadow.rs`, `safecopy.rs`, `vmcalls.rs`, `host.rs`
  solo hay contadores y lecturas de reloj; los lectores de texturas (fase
  1) tienen prueba byte a byte; los pipelines conservados son el mismo
  objeto (prueba). Leer no es ejecutar: es «no se ve cómo», no «probado
  que no».

Lo que el log sí muestra distinto, y nadie había mirado: **las dos
instalaciones nunca corrieron con los mismos ajustes.**

| | Oficial (bien) | Fork (bloques) |
|---|---|---|
| Resolución de render (DLSS a 1920x1080) | 640x368 (`ultra performance`) 43 de sus 60 minutos; 960x544 12 min; 1120x624 solo 4 min, en menús | 1120x624 (`balanced`) toda la sesión |
| Frames del título | 60 (`LARP_FRAME_RATE=60` del lanzador) | 30 (`frame_rate=30`, `desired_fps=30`) |
| Ajustes del juego puestos por la capa | ninguno | `mirror_quality=medium`, `texture_streaming_quality=medium` (el del título: low), `ped_max_texture_quality=medium`, `ped_prop_max_texture_quality=medium`, `motion_blur=off` |
| Partida | la suya (otro lugar y hora) | la suya |
| Lanzador | `-skipToIIS`, `LARP_TRAINER=1`, `LARP_DS_TRIGGERS=1`, `LARP_PROMPTS=auto` | `borderless`, `LARP_PRELOAD_THREADS=high`, `mnk` |

Las primeras sesiones del fork (104258, 104625) corrieron con todo por
defecto, pero con los dos cambios de imagen encendidos; la única sesión
con ellos apagados (132730) es la de la tabla. Así que hoy no hay ninguna
pareja de sesiones que difiera solo en el exe.

Candidatas que quedan, sin orden de certeza:

1. **Los ajustes o la escena, no el código.** El título de la entrada de upstream
   para este síntoma dice «Worse Above 1080p»; no dice por qué.
2. **Los 70 commits de upstream entre `c048b3a` y el `main` mezclado**
   (8.924 líneas en 95 archivos). Los que tocan lo que un pase de luces
   por baldosas lee: `5b29228` (las barreras de UAV de los pases de ray
   tracing pasan de «todas» a las de un recurso, y el barrido de cada 5 s
   ya no espera a la tarjeta), `a7b8618` (cada búfer se sube una vez por
   envío y no por lista), `dfd23d1`/`eab4d21` (el tipo de las vistas
   nulas), `a582c51` y `b5cc12a` (`shadow.rs`), `9d68c33` (vistas
   preparadas). Ninguno se pudo señalar leyendo.
3. **`0aa7934094794dbf`**, el único shader que el oficial sustituye y el
   fork traducía. Es `CS_FormulaOperation` (las expresiones del grafo de
   animación), no un pase de luces: poco probable. Ya está igualado
   (abajo).
4. Nuestras fases, por algo que el diff no deja ver.

| Cambio | Interruptor | Comprobado | Por mirar con el juego |
|---|---|---|---|
| Las tres fuentes que el paquete `v1.1.6` de upstream tiene y `main` no, tomadas tal cual de su commit `44b6a8d` (ramas `amd-test`, `linux-test`, `amd-v1.1.8`): `0aa7934094794dbf.compute.hlsl` y los `.interface` de `6871d6e4b3ac9a10` y `926c46bab3b86bd6`. Nada más de ese commit: ni su `lower.rs` ni su `shader_replace.rs` (el exe del `v1.1.6` lee esos archivos sin ellos; el nuestro es el mismo lector). Con esto el fork sustituye los mismos 86 programas que la instalación que se ve bien. Los dos `.interface` solo se usan si el programa no traduce, y traduce: no cambian nada | no hay interruptor por shader: para volver a la traducción, borrar `0aa7934094794dbf.compute.dxil` de `bin\shader-replace` y de su `heap-2097152` | PC del usuario (`cargo build --release -p larp`, 80 s): `target\shader-replace` tiene todo lo que tiene la carpeta del `v1.1.6`; `0aa7934094794dbf.compute.dxil` sale **idéntico byte a byte** al del paquete en los dos tamaños de heap (SHA-256 `2b648af9...` y `ca5af60a...`), los dos `.interface` también, y los otros 172 `.dxil` comunes siguen idénticos. La imagen no se comprobó | En el log, `shader replacements: folder read ... usable=86 ... with_interface=7` y una línea `shader replaced hash="0aa7934094794dbf"`. En la imagen: las caras (es el shader de la animación facial). Y si los bloques siguen |
| `docs/launchers/PRUEBA-fork-como-el-oficial.bat`: lanza el `larp.exe` del fork con una copia de los datos de la instalación oficial (ajustes de la capa, ajustes del juego y partida; la copia va a `prueba-oficial\data`, la carpeta oficial solo se lee) y con las variables y argumentos de su `launch.ps1`. Usa la caché y los shaders del fork | — | PC del usuario, en seco y sin el juego (un `larp.exe` de pega en una carpeta de `target`): sin errores de sintaxis; copia los 12 archivos de `Larp\data` con sus tamaños; al programa le llegan solo las 11 variables del `launch.ps1` oficial (una `LARP_DISPLAY_MODE` puesta a mano en la consola se borra). Con el título no se ejecutó | Abajo |
| Traídos de upstream con `git cherry-pick -x`: `f41cf45` (`LARP_DXC_JOBS`) y `56d48d4` (el salto de `191ecaed66eea3b1` solo para RTX 50 con driver 616-620, y ahí con la variante `-Od` de `bin\shader-replace\nvidia-od\`) | `LARP_NVIDIA_SHADOW_REPLACE` (`1`/`o3`, `od`, `0`) | las dos pruebas unitarias de upstream; el paso `Package` exige el archivo | Nada con el driver 621.47. Si el driver baja a 616-620: la línea `shader replacement using -Od variant` |
| El paso `Package` del workflow falla si a una fuente de `shaders/replace` le falta su `.dxil` (los dos tamaños de heap y los `-Od`), su `.views` o su `.interface`, o si la carpeta tiene un archivo que ninguna fuente produce | — | en cada push | — |
| `LARP_FMA_LEGACY` quitado del todo: `lower.rs`, `opcodes.rs` y `lib.rs` vuelven a ser los archivos de upstream | ya no existe | Linux: las pruebas de `larp-shader`, el oráculo de LLVM y `dxil-spirv`. Y los 745 programas de la prueba `dxil_spirv` (incluidos los tres de multiplicación-suma) dan el mismo DXIL, byte a byte, traducidos por `6b3098c` con el interruptor sin definir y por este árbol | El pelo al sol ya se veía bien con `6b3098c` |

**Las pruebas que deciden, en este orden. Cada una es una acción.** Mirar
siempre el mismo sitio y a la misma hora del juego: una pared o el suelo
con sombra de un edificio y luces de farolas.

1. *Sin tocar nada del fork:* abrir la instalación **oficial** como
   siempre y, en F10, poner `upscaler_mode` en `balanced` y `frame_rate` en
   30 (lo que usó el fork). Si aparecen los bloques, es el ajuste y no el
   código: fin.
2. Tras actualizar el fork (abajo), jugar con el lanzador de siempre. Si
   los bloques ya no están, era `0aa7934094794dbf`.
3. Doble clic en `PRUEBA-fork-como-el-oficial.bat` (copiarlo junto a los
   otros lanzadores): el fork con la partida y los ajustes del oficial.
   - Imagen bien: el código del fork dibuja bien en las condiciones del
     oficial. Sin salir, en F10 pasar a `balanced` y luego a 30 frames: el
     cambio que traiga los bloques es la causa.
   - Bloques: es el código. Lo siguiente es saber si es de upstream o
     nuestro: instalar el `v1.1.10` oficial (nuestro `main` mezclado más 23
     commits) en otra carpeta y mirar el mismo sitio. Con bloques ahí es
     de upstream, y se busca entre los commits de la candidata 2; sin
     ellos es nuestro, y se busca fase por fase.

Qué produce ahora el build en `target\shader-replace`: **245 archivos**
(contado en el PC del usuario): los 243 del paquete `v1.1.6` de upstream,
todos, más `nvidia-od\191ecaed66eea3b1.compute.dxil` y
`nvidia-od\heap-2097152\191ecaed66eea3b1.compute.dxil`. Hay que copiar la
carpeta entera con sus subcarpetas (`heap-2097152`, `nvidia-od`).

Recompilar tras actualizar: los shaders se traducen todos de nuevo (se
tocó `crates/larp-shader/src` en `d3a7ce2`), pero el DXIL de cada
traducción es el mismo que escribía `6b3098c` (fila de arriba), que es el
exe con el que se llenó la caché de la última sesión: los blobs de los
pipelines se encuentran por su nombre. Se compila uno: el pipeline de
cómputo de `0aa7934094794dbf`. La última vez el arranque tardó 13 minutos
porque además compiló 10.077 pipelines (`created_without_blob=10077`);
esta vez esa cifra, en la línea `pipelines: every queued one is made, the
title gets its input`, debe ser de unidades, y el arranque más corto que
aquel. Cuánto exactamente no se midió: la traducción sola no tiene línea
propia en ese log.

No se hizo, y por qué:

- Dar una causa. Con los datos de hoy sería elegir una candidata.
- Mezclar otra vez el `main` de upstream (75 commits por delante): cada
  merge es una tanda de cambios que el usuario tendría que volver a
  validar, y ninguno de esos commits dice arreglar esto.
- Traer el resto de `44b6a8d` (su `lower.rs`, sus cambios a otros cinco
  shaders): es de otra rama, cambia la traducción, y el exe que se ve bien
  no lo tiene.
- Revertir `5b29228` u otro commit de upstream a ciegas: cambiaría la
  imagen o los tirones sin evidencia de cuál es.
- Cambiar el lanzador `3-Play-SeriesS-KBM.bat`: ninguna de sus variables
  toca el camino de la imagen.

### Problema 2: pipelines compilados desde cero en mitad del juego

Medido (sesión de 87.077 frames): 24 pipelines compilados por hilos del
título sin entrada en disco, 18,1 s, el más largo 2,2 s; 3,3 s de ese
tiempo traduciendo shaders. Todos `[mesh, pixel]`. La sesión anterior: 3.

Qué se descartó leyendo el código:

- **Que el arranque se salte un pipeline por un blob de otra traducción.**
  El nombre del blob (`blobs::name`) es el hash del DXIL de la traducción
  de esta ejecución, de la firma raíz y del estado; el salto
  (`unless_on_disk`) ocurre dentro de `HostPipeline::new`, con ese nombre
  ya calculado. Tras retraducir, un nombre viejo no coincide con nada.
- **Que un pipeline del título sean varios del host** y el salto del
  primero deje otro sin crear: cada uno es un solo objeto del host.

Qué queda, y es lo que encaja con «traducciones en el draw»:

- **Variantes de máscara de quad que ninguna ejecución había pedido.** El
  título dice que un draw deja fuera píxeles de cada quad (objetos que
  aparecen o desaparecen con un tramado) solo en ese draw
  (`draw.rs`, `quad_pipeline`). La variante es otro pipeline, con otra
  traducción del shader de píxeles; no está en ninguna lista hasta que un
  draw la pide (`created::note_quad`), así que su primera petición traduce
  y compila con el frame parado. Upstream decidió no crearlas todas al
  arranque (serían otras ~85.000; `listed()`).
- Pipelines que el título crea por primera vez jugando y la lista no
  tenía («tens more in minutes of play», `created.rs`).

**¿Una retraducción deja sin efecto lo que `quad-pipelines.txt` dio al
siguiente arranque?** No. La sesión de los 24 fue la primera tras
retraducir (el exe de `6b3098c` cambió el DXIL de los shaders con
multiplicación-suma), y se miró si las variantes ya apuntadas tuvieron que
compilarse otra vez en su draw:

- Las listas nombran cada pipeline por los hashes del título y su estado
  (`make::key_of`, `quad_key`), no por la traducción. Lo que cambia al
  retraducir es el nombre del blob, y entonces el arranque compila en vez
  de cargar, pero **en los hilos de trabajo y antes de dar el control al
  jugador**: `listed()` encola cada creación apuntada y su variante
  apuntada, haya o no blob.
- El log de esa sesión lo confirma: `those of the title's creations in
  earlier runs are queued listed=88512 queued=88512 quad_mask_variants=261`
  y, 13 minutos después, `every queued one is made, the title gets its
  input made=88776 loaded_with_blob=2727 skipped_with_blob=75972
  created_without_blob=10077`. Las 10.077 compilaciones de la retraducción
  se hicieron ahí, no jugando; la cola no volvió a crecer.
- Luego los 24 no estaban en ninguna lista: son de las dos clases de
  abajo. Que fueran 24 y no 3 no lo explica la retraducción; lo dirá la
  línea nueva.

Las dos clases **ya quedan apuntadas para el siguiente arranque**
(`quad-pipelines.txt`, `created-pipelines.bin`): cada una se paga una vez
por instalación, y más en una sesión larga por zonas nuevas, que es lo que
separa 24 de 3. No es un hueco de la lista. Cuál de las dos fueron los 24
no se puede saber sin el log nuevo.

| Cambio | Interruptor | Comprobado | Por mirar con el juego |
|---|---|---|---|
| La línea `pipelines made by the title's threads in play` dice además, de los compilados y de los cargados con blob, cuántos eran de cada clase: variante que ninguna ejecución había pedido, variante que la lista tenía, creación del título que la lista no tenía, listado al que ningún hilo de trabajo había llegado, y creado en el arranque y liberado. También cuántas variantes nuevas eran de un pipeline conservado desde el arranque (lo que habría acertado crear sus variantes por adelantado), y los tiempos por partes separados para cargas y para compilaciones. La línea `a draw or dispatch waited for its pipeline in play` dice si era una variante | ninguno: son líneas | `kept_tests.rs` en GitHub escribe la línea | La línea entera de la siguiente sesión |
| Un draw puede no esperar a su variante de máscara de quad: la crea un hilo de trabajo y entre tanto el draw se dibuja entero con el pipeline base (lo que `draw.rs` ya hace mientras una variante se crea) | `LARP_PIPELINE_QUAD_WAIT` (`1`, espera como siempre; **`0` no espera: por probar con el juego**) | `kept_tests.rs`: con el interruptor apagado la primera petición no espera ni crea, un hilo de trabajo la crea y es el mismo pipeline que recibe una petición que espera; la variante queda en la lista del siguiente arranque | Con `0`: los segundos de `PipelineMake` en la última línea `hitch:` y, en la imagen, objetos que aparecen o se desvanecen mostrándose enteros durante un instante la primera vez. Solo merece la pena si la línea de arriba dice que lo compilado eran variantes |
| Prueba nueva, sin cambio de código: el arranque tras una retraducción. En `kept_tests.rs`: una creación apuntada con su registro, su variante pedida en un draw, las listas guardadas, **todas las entradas de blobs borradas** (un nombre que ninguna entrada tiene es lo que deja una retraducción) y los pipelines del proceso olvidados; `listed()` encola la creación y su variante, los hilos de trabajo compilan las dos (2 sin blob, 0 con blob), y el primer draw de la variante la encuentra hecha: no espera, no crea, y recibe el mismo pipeline que el draw de la primera ejecución | — | PC del usuario, en la RTX 5070 Ti: `LARP_SHADER_REPLACE=0 cargo test -p larp-gpu --lib pipelines_kept_for_earlier_runs_draws_are_the_ones_first_draws_make_and_are_not_waited_for -- --ignored --test-threads=1 --nocapture`, `ok` en 0,39 s; su log: `those of the title's creations in earlier runs are queued listed=1 queued=1 quad_mask_variants=1`. La primera versión de la prueba falló ahí (su registro no llevaba los shaders); corregida en `54a6396`. En GitHub **no pasaba** (ejecuciones 47692633448 y 47694917647: «no folder of blob entries to delete»): el adaptador por software no tiene identidad de driver, los blobs se quedan en el proceso y no hay carpeta que borrar. La fase 7 lo corrigió: ahí la prueba no cuenta las compilaciones del arranque y comprueba el resto | — |
| La creación por adelantado de la fase 5 queda apagada | `LARP_PIPELINE_AHEAD` (`0`; `1` la enciende) | la prueba de la fase 5 sigue corriendo con el interruptor forzado | Nada: acertó 12 de 2.510, 1 de 2.419 y 53 de 4.976 encolados, reteniendo de 200 a 320 MB |

La carga de un blob que tardó 699 ms (53 cargas, 1.450 ms): la lectura de
las entradas y su hash sumaron 90,9 ms entre las 77 creaciones, así que
esos 699 ms no son nuestra lectura; son la llamada del driver o una
traducción. La línea nueva separa las partes de las cargas.

### El tirón de 2,2 a 2,6 s al entrar al mundo

Sin arreglo, a propósito: no se sabe qué es. Lo que cambió es lo que dice
el log.

| Cambio | Interruptor | Comprobado | Por mirar con el juego |
|---|---|---|---|
| La línea que cierra un tirón nombra la espera más larga vista **durante todo el tirón** (el hilo vigilante mira cada 100 ms mientras dura), con sus ms. Antes solo se miraba una vez, a los 500 ms: una espera que empezara después no salía | `LARP_HITCH_MS` | compila para Windows; sin prueba de ejecución | `hitch: a frame began after N ms, longest wait of ours for X (M ms of it seen)` |
| Las dos llamadas a la librería que crean la «feature» de DLSS y la de generación de frames quedan anotadas en el hilo que las hace (`FeatureMake`). El log las muestra 1 o 2 s antes del primer frame del mundo en todas las sesiones | ninguno | compila para Windows | Si el tirón de la entrada sale como `FeatureMake`, es eso (argumento 0: DLSS; 1: generación de frames), y el siguiente paso sería crearlas antes o fuera de ese hilo. Si sigue «no wait of ours», no lo es |

Comprobado en el PC del usuario al cerrar la fase (commit `54a6396`, GPU
real, sin `LARP_WARP*`, `larp.exe` sin correr):

- `cargo build --release -p larp`: bien, 80 s.
- `cargo test --workspace --no-fail-fast`: bien, 29 s (larp 29, larp_core
  17, larp_formats 38, larp_game 61, larp_gpu 123, larp_hle 97,
  larp_loader 3, larp_shader 6; ningún fallo).
- Las pruebas sobre el dispositivo de la capa, como las corre el workflow:
  la de pipelines conservados (arriba); la de creación por adelantado
  (`released_pipelines_made_ahead_...`, `ok`); y con
  `LARP_TEXTURE_DETILE_GPU_MB=128` las cinco de
  `every_rebound_stride_table...`, `wait32_mask...`,
  `page_boundary_shader_cache...`, `a_burst_of_unread_uploads...` y
  `uploads_detiled_on_the_card...` (`5 passed`; la tarjeta reordenó 546
  subidas en 4.617 dispatches, iguales a las de la CPU).

Sin comprobar en esta fase:

- La imagen, en ningún caso: nada de esto se ejecutó con el título.
- La causa de los bloques (problema 1).
- Qué clase eran los 24 pipelines compilados.
- `LARP_PIPELINE_QUAD_WAIT=0` con el título.
- Cuánto tarda el arranque que retraduce sin compilar.

### Qué mandar de la siguiente sesión

Del log de `LarpFork\logs` (o `larp.exe zip-logs`):

- `shader replacements: folder read ...` (debe decir `usable=86
  with_interface=7`) y la línea `shader replaced hash="0aa7934094794dbf"`.
- `pipelines: every queued one is made, the title gets its input ...` con
  su hora y la hora de la primera línea del log (cuánto tardó el arranque
  y cuántos compiló).
- La última `pipelines made by the title's threads in play ...` entera
  (ahora dice de qué clase era cada compilado) y la última `pipelines
  asked for by draws and dispatches this run ...`.
- Todas las líneas `hitch:` y las `a draw or dispatch waited for its
  pipeline in play`.
- La última `times between presents over the run`.
- De las pruebas del problema 1: qué se vio en cada una (bloques sí o no,
  en qué sitio), y el log de la de `PRUEBA-fork-como-el-oficial.bat`
  (`larp-PRUEBA-oficial-*.log`), con sus líneas `DLSS: feature made
  render=...` y `settings ...`.

## Fase 7: las variantes por adelantado en el arranque y una lista semilla

Lo que quedaba tras la fase 6 (sesión de 87.077 frames): 24 pipelines
compilados desde cero con el frame parado (18,1 s, el más largo 2,2 s) y
53 cargados desde su blob en el hilo del título (1,45 s, uno de 699 ms).
Lo que ningún arranque puede tener hecho son las variantes de máscara de
quad que ninguna ejecución pidió (el título solo las nombra en el draw) y
los pipelines que el título crea por primera vez jugando. Esa sesión se
jugó con un exe anterior a la línea que los clasifica, así que **sigue sin
saberse cuántos de los 24 eran variantes**.

Medido en el PC del usuario para dimensionar (solo lectura, sin lanzar el
juego): `drawn-pipelines.txt` tiene 2.601 pipelines y 203 MB de blobs
(82 KB de media, el mayor 412 KB); `quad-pipelines.txt`, 291. El arranque
conserva los 2.601 (caben en 512 MB) y sobran unos 300 MB del presupuesto.
Es decir: tras varias sesiones, solo a uno de cada nueve pipelines
dibujados se le ha pedido alguna vez su variante.

Las tres estrategias, juntas:

| Estrategia | Interruptor y valor por defecto | Cambia la imagen | Qué cuesta |
|---|---|---|---|
| 1. Crear en el arranque la variante de cada pipeline conservado, aunque nadie la haya pedido | `LARP_PIPELINE_VARIANTS_AHEAD` (**activo**; `blob` = solo sus blobs; `0` = como antes) | No: es el mismo objeto que crearía el draw (prueba abajo) | Una vez: compilar unas 2.300 variantes en el menú, del orden de 3 minutos (estimado, abajo). Después, en cada arranque: cargarlas desde sus blobs (segundos) y hasta el resto del presupuesto en memoria (unos 190 MB estimados con la lista de hoy). Nueve de cada diez no se pedirán nunca, según la lista |
| 2. Lista semilla: lo que dibujaron sesiones anteriores, llevado a otra instalación | El archivo `bin\pipeline-seed.txt`; sin archivo no hace nada. `LARP_PIPELINE_SEED=<archivo>` nombra otro, `=0` lo ignora. **No se distribuye ninguno** | No: mismos objetos, creados antes | En la instalación que la recibe: memoria dentro del mismo presupuesto y esas cargas en el menú. Solo sirve en una instalación sin historial propio (o con menos) |
| 3. No esperar a la variante: el draw se dibuja entero con el pipeline base mientras un hilo de trabajo la crea (fase 6) | `LARP_PIPELINE_QUAD_WAIT` (`1`, espera; **`0` sigue por probar**) | **Sí**: objetos que aparecen o se desvanecen se ven enteros un instante la primera vez | Nada de tiempo. Con la 1 activa solo actúa sobre las variantes de pipelines no conservados |

Se componen: la 2 decide qué pipelines se conservan en una instalación
nueva, la 1 crea las variantes de todos los conservados (propios o de la
semilla), y la 3, si se enciende, cubre lo que quede.

### 1. Variantes por adelantado

Qué pipelines pueden tener variante (leído en `pipeline/host.rs`,
`HostPipeline::new` con `quad`, y `pipeline.rs`, `quad_translated` y
`quad_mask_stage`): **todos los gráficos**, con dos excepciones.

- Con etapa de píxel: la variante es la traducción del mismo programa que
  empieza descartando los píxeles que la máscara deja fuera
  (`larp_shader::emit::translate_quad_masked`). No hay variante si el
  programa de píxel está sustituido por uno de `shader-replace`
  (`Translated::replaced`) o no traduce.
- Sin etapa de píxel (solo profundidad): se le añade una etapa de píxel
  generada (`larp_shader::emit::quad_mask_ps`) a partir de la salida de su
  primera etapa.
- Los de cómputo no tienen.

Que un draw pida la variante no depende del pipeline sino de que el título
ponga una máscara de muestras por quad distinta de la del pipeline en ese
draw (`draw.rs`, `quad_class_of`): no se puede saber antes. Por eso se
crean las de todos los conservados y la línea de la ejecución dice cuántas
se pidieron.

Qué hace el arranque ahora (`make.rs`, `at_start`, `variants_ahead`):

- Por cada pipeline gráfico que conserva para los draws de ejecuciones
  anteriores, si ninguna lista tiene su variante, la encola también. Es el
  mismo `Pending` que encontrará el draw (misma clave `quad_key`, por
  `shared`) y lo crea la misma llamada (`Pending::make`,
  `HostPipeline::new(.., true)`), con el mismo nombre de blob.
- Las crean los hilos de trabajo **dentro de la retención del menú**,
  contadas en la barra de progreso. Se eligió eso y no «después, a baja
  prioridad»: fuera de la retención competirían con la carga del mundo y
  el primer draw las esperaría igual; dentro, el coste es tiempo de menú
  una vez y el resultado no depende de cuándo pulse el jugador.
- Se conservan vivas dentro de lo que la lista deja del presupuesto
  (`LARP_PIPELINE_KEEP_MB` menos los blobs de la lista), en el orden de la
  lista, contando cada variante como el blob de su pipeline (el suyo no se
  conoce hasta crearla). Al crearla se comprueba con su blob real que el
  total no pasa de ese hueco (`guess_fits`); la que no cabe se libera y
  queda su blob. Lo que no entra en el hueco se crea solo por su blob y en
  los arranques siguientes ni se crea (el blob está).
- No se intenta la de un pipeline cuyo programa de píxel está sustituido o
  cuya traducción falla: quedaría un aviso en el log por algo que nadie
  dibuja. Si un draw la pide, responde como antes.
- Cada variante de un programa de píxel retiene además su traducción en
  memoria, como todas las traducciones (`pipeline.rs`, `KEPT`): como mucho
  una por pipeline conservado. Cuánto es no se midió.

Coste estimado de la primera vez, sin medir: el arranque que compiló
10.077 pipelines tardó 13 minutos (13 por segundo con 12 hilos de
trabajo); a ese ritmo, 2.300 variantes son unos 3 minutos de menú. Después
son cargas desde blob: las 53 medidas en hilos del título dieron 27 ms de
media, que entre 12 hilos de trabajo serían unos 5 s por arranque.

### 2. Lista semilla

`drawn-pipelines.txt` y `quad-pipelines.txt` empiezan vacíos en una
instalación nueva: la primera sesión del usuario en una carpeta nueva tuvo
40 s de tirones por eso. Sus claves son hashes de los hashes de los
shaders del título y del estado gráfico (`make::key_of`, `quad_key`): no
llevan contenido del juego y son las mismas en cualquier PC.
`created-pipelines.bin` y `created-shaders.bin` sí llevan bytes del título
y **no se exportan nunca**; los blobs son del driver y no sirven en otro PC.

- **Formato** (`crates/larp-core/src/pipeline_seed.rs`): texto. Primera
  línea `larp-pipeline-seed 1`; luego `d <clave> <bytes del blob>` por
  pipeline dibujado, en el orden de la lista (los de la última ejecución
  primero), y `q <clave>` por pipeline con variante pedida. Una clave son
  32 dígitos hexadecimales.
- **Cómo se produce**: `larp.exe pipeline-seed` lee esas dos listas de la
  caché de pipelines (`--from <carpeta>` para otra) y escribe
  `pipeline-seed.txt` en la carpeta de encima de `bin` (`--out <archivo>`
  para otro sitio). Se niega a escribir dentro del árbol de fuentes. Solo
  copia líneas que son clave y tamaño.
- **Dónde va**: junto a `larp.exe` de la otra instalación,
  `bin\pipeline-seed.txt`.
- **Qué hace el arranque** (`created::seed`, `make::listed`): la lee
  detrás de las listas propias. Primero el historial de la instalación,
  dentro del presupuesto; después, en lo que sobre, los pipelines de la
  semilla que el historial no tiene. Sus variantes listadas se crean con
  sus pipelines. Los tamaños de la semilla son de otro PC: lo conservado
  por ella se limita además con los blobs reales, como las variantes.
- **En una primera ejecución** la lista de creaciones está vacía y el
  título crea todo su conjunto mientras carga. La semilla se aplica **a
  cada creación según llega** (`make::created` → `at_start`): una búsqueda
  en un conjunto por creación. El pipeline nombrado se crea y se conserva
  en vez de liberarse, y su variante con él. Sin semilla ese camino no
  existe: el comportamiento es el de antes.
- La semilla no se copia a las listas propias: estas siguen siendo solo lo
  que esta instalación dibujó, y un `pipeline-seed` hecho aquí no
  reexporta la semilla recibida.
- Un archivo de más de 4 MB, que no es texto o cuya primera línea es otra
  se dice con un aviso y no se usa; las líneas que no son de la semilla se
  saltan; como mucho 32.768 de cada clase. El arranque sigue.

**No hay ninguna semilla en el repositorio ni en el build.** Distribuir
una lista es decisión del usuario. (Cambió en la fase 9: el usuario
decidió incluirla y el build lleva una dentro; ver allí.)

### Qué demuestra la prueba

`quad_mask_variants_made_at_the_start_and_seeded_pipelines_are_the_ones_first_draws_make_and_are_not_waited_for`
(`make/variants_tests.rs`), sobre el dispositivo de la capa, con 12
pipelines creados, dibujados y apuntados como en una primera ejecución:

1. Arranque con el interruptor apagado: solo la variante listada se crea;
   las demás ni se encolan, y la primera petición de una espera. Lo que
   recibe ese draw es la referencia.
2. Arranque con `blob`: los hilos de trabajo compilan las 10 variantes sin
   lista (10 compilaciones exactas) y las liberan. La primera petición de
   4 de ellas las crea desde ese blob (4 cargas, 0 compilaciones) y recibe
   lo mismo que la creación directa de `HostPipeline::new(.., true)`, que
   es la llamada del draw.
3. Arranque activo: las 6 que siguen sin lista se crean y se conservan. Sus
   primeras peticiones las encuentran: ninguna espera, ninguna creada por
   el hilo que pide, ningún pipeline creado en el draw, y lo que recibe
   cada una es igual campo a campo a la referencia. Quedan apuntadas para
   el arranque siguiente.
4. Una conservada «por si acaso» cuyo blob no cabe en el hueco se libera, y
   su draw la crea como antes y recibe lo mismo.
5. Primera ejecución de otra instalación con la semilla exportada de las
   listas de esta: sin lista de creaciones, los 12 pipelines llegan por la
   creación del título, se conservan sin que ningún draw los pida, sus
   variantes también, y el que la semilla no nombra se libera como antes.
   Las 24 primeras peticiones encuentran el suyo: ninguna espera ni crea.
   Lo recibido es igual a lo que dibujó la primera instalación. Las listas
   propias de la segunda acaban con sus 24 y nada más.

Lo que **no** demuestra: las variantes de un programa de píxel real (los
pipelines de la prueba solo tienen programa de vértices, así que su
variante es la de la etapa de píxel generada; el otro camino pasa por las
mismas funciones pero no se ejecutó aquí); tiempos; ni nada con el título.

Pruebas puras: formato, exportación de ida y vuelta, archivo hostil y
variable (`pipeline_seed.rs`, 6, corren en Linux); mezcla detrás de las
listas propias, lectura de un archivo que no es semilla, elección de las
variantes dentro del hueco (`created.rs`, 3); el interruptor y el límite
por blobs reales (`make.rs`, 2); el subcomando (`pipelineseed.rs`, 1).

### La carga de 699 ms y el hash del DXIL

Una de las 53 cargas desde blob en hilos del título tardó 699 ms. Se miró
si una carga vuelve a traducir o a calcular hashes en el hilo que pide:

- No retraduce: la traducción queda en el `Shader` (`OnceLock`) desde que
  el arranque creó el pipeline por primera vez.
- Sí vuelve a calcular el nombre del blob (`blobs::name`: BLAKE3 del DXIL
  de cada etapa) y el hash del blob leído. Lo primero cae en «the rest» de
  la línea de esa sesión: **33,4 ms entre las 77 creaciones** (0,4 ms cada
  una). Lo segundo está dentro de «reading entries»: 90,9 ms entre las 77.
- Así que los 699 ms no son nuestros hashes: son la llamada de creación
  del driver (16.097 ms de los 19.508) o una traducción (3.262 ms). **No
  se cambió nada.** La línea de la fase 6 separa ya las partes de las
  cargas de las de las compilaciones; la siguiente sesión dice cuál fue.

### Comprobado, y dónde

En el PC del usuario (RTX 5070 Ti, sin `LARP_WARP*`, `larp.exe` sin
correr), commit `da1c4d5`:

- `cargo build --release -p larp`: bien, 79 s.
- La prueba nueva, en un proceso propio con `LARP_SHADER_REPLACE=0`:
  `cargo test -p larp-gpu --lib quad_mask_variants_made_at_the_start_and_seeded_pipelines_are_the_ones_first_draws_make_and_are_not_waited_for -- --ignored --test-threads=1 --nocapture`:
  `ok`, 0,42 s, a la primera. Su línea: `queued 18; kept 8, made for
  their blob and released 10, ... made and released past the room 1; first
  asks for a variant: found theirs kept 6, made theirs then from the blob
  made ahead 5, of no list and none made ahead (misses, made then) 2; kept
  and not asked for yet 2; pipelines only the seed list names: kept 22,
  ... first asks that found theirs kept 12`.
- Las dos pruebas que comparten código (`pipelines_kept_for_earlier_...`,
  `released_pipelines_made_ahead_...`): `ok` las dos.
- `cargo test --workspace --no-fail-fast`: bien, 58 s (larp 30, larp_core
  23, larp_formats 38, larp_game 61, larp_gpu 128, larp_hle 97,
  larp_loader 3, larp_shader 6; ningún fallo).
- `larp.exe pipeline-seed --from ...\LarpFork\cache\pipelines --out
  %TEMP%\...`: 2.601 líneas `d` y 291 `q`, 117.450 bytes, **ninguna línea
  fuera del patrón** `larp-pipeline-seed 1 | d <32 hex> <número> | q <32
  hex>`; el archivo se borró después. Con `--out` dentro del clon se niega
  («inside the larp source tree») y no escribe nada. Las listas de la
  instalación quedaron como estaban.

En GitHub (adaptador por software): la prueba nueva pasó también
(ejecución 47697623564). Esa ejecución quedó en rojo por la prueba de la
fase 6 de arriba, que ya fallaba antes; corregida en `b3deaee`, cuya
ejecución (47698617800) está en verde en los cuatro jobs. En el PC del
usuario, con `b3deaee`: la prueba de la fase 6 y la nueva, `ok` las dos
(la de la fase 6 sigue contando ahí las compilaciones: los blobs están en
disco), y `cargo build --release -p larp` bien, 67 s.

### Qué verá el usuario al actualizar

1. **El primer arranque tarda más en el menú, una vez**: la barra de
   pipelines cuenta además las variantes (unas 2.300 con sus listas de
   hoy) y las compila. Estimado: 3 minutos; no medido. Si se corta a
   medias, el siguiente arranque sigue con las que falten.
2. Los arranques siguientes cargan esas variantes desde sus blobs: unos
   segundos más de menú (estimado), y hasta unos 190 MB más de memoria del
   proceso (estimado por los blobs de sus pipelines; el máximo es lo que
   sobre de `LARP_PIPELINE_KEEP_MB`).
3. Jugando: si los pipelines compilados en mitad del juego eran variantes
   de pipelines ya dibujados antes, dejan de compilarse en el draw. Si
   eran pipelines que el título crea por primera vez jugando, o variantes
   de pipelines nunca dibujados, esto no los toca (esos quedan apuntados
   para el arranque siguiente, como antes).
4. La imagen no cambia.

Para volver a lo de antes: `LARP_PIPELINE_VARIANTS_AHEAD=0`. Para pagar
solo el disco y no la memoria: `=blob` (la primera petición carga el blob
en el hilo del título, milisegundos en vez de una compilación).

Para hacer y usar una semilla: tras jugar, `bin\larp.exe pipeline-seed`
escribe `pipeline-seed.txt` en la carpeta de la instalación (la de encima
de `bin`); copiarlo a `bin\` de la otra instalación. En la propia no
aporta nada: ya tiene sus listas.

### Qué mandar de la siguiente sesión

Del **primer** arranque tras actualizar y de una segunda sesión:

- `pipelines: of the N kept for the draws of earlier runs, M have no quad
  mask variant in the lists ...` (cuántas variantes son, cuántas se
  conservan) y `pipelines: of N graphics pipelines the draws of earlier
  runs asked for ...`.
- `pipelines: those of the title's creations in earlier runs are queued
  ... quad_mask_variants_made_ahead=...` y `pipelines: every queued one is
  made, the title gets its input ...`, las dos **con su hora**: la
  diferencia es lo que duró la retención (la primera vez, con las
  compilaciones; la segunda, con las cargas).
- La última `quad mask variants made at the start for the pipelines kept
  from it ...` entera (4 renglones): `kept`, `found theirs kept`
  (**aciertos**), `kept and not asked for yet` con sus MB
  (**desperdicio**), `of no list and none made ahead (misses, made then)`
  (**fallos**: variantes que aún se crean en un draw), `none to make`.
- La última `pipelines made by the title's threads in play ...` entera:
  ahora tiene seis clases; lo compilado debería quedar en «pipelines the
  title created in this run that the list ... lacked» y poco más.
- La última `pipelines asked for by draws and dispatches this run`, las
  líneas `hitch:` y `times between presents over the run`.

Cómo leerlo: si «found theirs kept» es una pequeña parte de «kept», la
memoria se gasta en vano y conviene `=blob`; si «misses» sigue alto, los
fallos son variantes de pipelines que no estaban en la lista de dibujados
y ahí solo sirve la estrategia 3 o una semilla.

No se hizo, y por qué:

- Crear las variantes de **todos** los pipelines del título (~88.000):
  upstream lo descartó (`listed()`), y serían horas de compilación para
  variantes que casi nunca se piden. Solo las de los conservados.
- Crearlas después de la retención, a baja prioridad: arriba.
- Reservar a las variantes una parte fija del presupuesto: lo dibujado
  antes es un hecho y las variantes una apuesta; toman solo lo que la
  lista deja.
- Guardar el tamaño real de cada variante para el arranque siguiente:
  haría falta otro archivo; el límite por blobs reales al crearlas ya
  acota la memoria.
- Aplicar a las creaciones que llegan lo que diga la lista **propia** sin
  semilla: cambiaría el comportamiento con el archivo ausente, y el
  encargo era que la ausencia fuera «apagado».
- Copiar la semilla a las listas propias: arriba.
- Meter en la semilla la lista de creaciones o los shaders, que harían que
  una instalación nueva compilara todo antes del menú: llevan bytes del
  título.
- Generar o incluir una semilla con las listas del usuario: es su decisión.
- Cambiar el valor de `LARP_PIPELINE_QUAD_WAIT`: sigue en esperar.
- Dejar de recalcular el hash del DXIL en cada recreación: 0,4 ms.
- `crates/larp-shader/src`: no se tocó; nadie retraduce por esta fase.

Sin comprobar:

- Todo con el título: cuánto dura el primer arranque, cuántas de las
  variantes creadas se piden, si los 24 compilados eran variantes, la
  memoria real que retienen.
- Variantes de un programa de píxel real hechas por adelantado (la prueba
  usa pipelines sin etapa de píxel). Riesgo que se asume y cómo salir: son
  compilaciones de pipelines que el driver nunca había visto en esta
  instalación; si alguna colgara o rompiera el compilador del driver en el
  menú, `LARP_PIPELINE_VARIANTS_AHEAD=0`.
- La memoria de las traducciones de las variantes (una por programa de
  píxel de los pipelines conservados).
- Una semilla hecha en otra tarjeta o con otro driver: las claves no
  dependen de eso por construcción (`key_of` solo ve hashes del título y
  estado), pero no se probó entre dos PCs.
- La semilla con el título real en una instalación nueva: la prueba lo
  hace con 12 pipelines de juguete.
- Wine/vkd3d-proton: solo se ejecutó en Windows.

## Fase 8: adónde se va el tiempo de un frame

Los tirones por pipelines casi han desaparecido, pero las escenas cargadas
van a 18-20 fps (54 ms por frame, 5.800 draws) y de esos 54 ms el log solo
explicaba unos 5 de «preparing» y a veces 12 de «on the GPU». **Esta fase
solo mide.** No cambia nada de lo que se graba en una lista, se envía o se
presenta, no toca `crates/larp-shader/src` (nadie retraduce) y no arregla
nada: la fase 6 enseñó lo que cuesta cambiar sin evidencia.

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| Tres líneas `frame costs per frame since the last such line (...)` cada cinco segundos junto a la línea de fps, y una vez por minuto las mismas tres `over the run` y `over the run's frames of 50 ms or longer` (las últimas de un log son las de la ejecución). Módulo nuevo `crates/larp-gpu/src/framecosts.rs`; los demás archivos reciben una línea por punto de entrada | `LARP_FRAME_COSTS` (activo, uno de cada 8 frames con las llamadas frecuentes cronometradas; `0`/`off` no cronometra nada ni dice líneas; `all` todos los frames; un número desde 2, uno de cada tantos) | Pruebas unitarias en `framecosts.rs`: el texto y la aritmética de las tres líneas, el interruptor, los contadores que la línea de fps pone a cero; y una con hilos: las llamadas de un hilo llegan a las sumas del frame, una llamada dentro de otra cuenta una vez, el hueco del hilo se libera al terminar y su handle se cierra. Dónde corrieron: abajo | Las líneas mismas. Que medir no cuesta: `times between presents over the run` con `LARP_FRAME_COSTS=0` y sin él, misma escena |

### Qué dice cada línea y cómo se mide

Un «frame» es el tiempo entre el regreso de un present y el siguiente, y
todo lo que cualquier hilo hizo en ese intervalo es de ese frame. El título
graba el frame siguiente mientras envía este, así que las sumas son de un
intervalo, no del trabajo de una imagen. Todo va dividido por los frames de
la línea.

**Línea 1** (todos los frames; lo que llega pocas veces por frame se
cronometra siempre):

- `N frames, X ms between presents; D draws, L title lists, S host
  submissions`.
- `the title's ExecuteCommandLists X ms`: tiempo de pared dentro de esa
  llamada del título, todos los hilos (`queue.rs`). Los envíos se hacen en
  el hilo del título que la llama, bajo el cerrojo de envíos: no hay un
  hilo de envío propio de la capa.
- `its queue and fence signals and waits`: `Signal`/`Wait` de cola y
  `SetEventOnCompletion`/`Signal` de fence.
- `its present X ms`: desde que el título llama a su present hasta que el
  frame queda contado (`queue.rs` → `Host::present`): la copia al back
  buffer, la generación de frames y el `Present` del swap chain que haga
  ese hilo, y la espera por el cerrojo que comparte con el hilo que
  reparte los frames generados.
- `its waits for a frame event asleep X ms`: lo que duerme `frame::wait`
  hasta el siguiente tic del intervalo que pidió el título. **Es el
  limitador**: con `frame_rate=30` el intervalo es 33,333 ms.
- `the swap chain's Present N calls X ms`: todas las llamadas a `Present`,
  las del título y las del hilo de la generación de frames (`host.rs`,
  `dlssfg.rs`). Con generación 3x deben salir 3 por frame.
- `submissions: preparing / title memory's copies / waiting for the card /
  copying back`: los contadores que ya tenía la línea de fps
  (`SUBMISSION_US`, `PREPARING`, `COPY_BACK` de `host.rs`), ahora también
  por frame lento. **«waiting for the card» es el «on the GPU» de la línea
  de fps: solo el tiempo que el hilo que envía se queda parado en un
  fence.** Con los envíos por adelantado (`late()`, lo normal) casi nunca
  espera, y por eso salía 0,0: no es tiempo de GPU.

**Línea 2** (todos los frames):

- `the game tick X ms (Y of it the driver's sleep before it)`: el tick del
  juego en el hilo de actualización del título (gancho `ingame_tick`), con
  lo que duerme Reflex antes (`reflex.rs`). El tick incluye la espera de
  ese hilo por el hilo de render, así que suele valer lo que el frame.
- `the card had work of ours queued X ms (P% of the frame)`: el frame
  menos el tiempo en que ninguna de las dos colas del host tenía nada
  nuestro pendiente (`CARD_CLOCK_US`, el reloj de la tarjeta que ya
  alimentaba el porcentaje del panel F9 y que el log solo decía en nivel
  debug). **Es la medida de GPU de esta fase**: cerca del 100 % la tarjeta
  es el límite; muy por debajo, la tarjeta espera a la CPU. Incluye la
  evaluación de DLSS y la generación de frames (van por nuestras colas);
  no las separa.
- `processor time: the process X ms, of it the K threads that have called
  the layer Y ms (update, render, presenting; the busiest)`: tiempo de
  procesador (`GetProcessTimes`, `GetThreadTimes`) del proceso y de cada
  hilo que ha llamado a la capa, leído en cada present. El hilo de
  actualización es el que ejecuta el tick; el de render, el que publica el
  token del frame; «presenting», el que presenta. `the busiest` es el hilo
  con más procesador en esos frames. **Un hilo cuyo procesador por frame
  se acerca al tiempo del frame es el cuello.** El paso de esa
  contabilidad puede ser tan grueso como la interrupción de reloj del
  sistema (no comprobado): vale como media de muchos frames.
- `writes the guards took N, X ms`: escrituras del título a memoria
  vigilada que atiende el manejador de la capa (ya contadas por la fase 2);
  es tiempo de la capa dentro del código del título.

**Línea 3** (solo los frames cronometrados, uno de cada 8; dice cuántos y
su propio tiempo entre presents):

- por grupo, `X ms in N calls`, suma de todos los hilos: `list state and
  draws` (los métodos de lista que pasan por `list::with_state`: estado,
  draws, dispatches; aquí dentro está también la petición del pipeline de
  cada draw), `other list calls` (reset, close, barreras, copias, clears,
  consultas, indirectos, escrituras y esperas de valor), `views`
  (`descriptor.rs`), `resources` (`resource.rs`: crear, mapear, liberar),
  `pipelines` (`pipeline.rs`: las creaciones del título), `the upscaler's
  dispatch` (la llamada de CPU que graba DLSS en la lista del título).
- `list calls came from T threads, X ms summed (R of the frame's time; Y
  ms on the busiest)`: cuántos hilos grabaron, la suma de su tiempo en
  llamadas de lista, esa suma dividida por el tiempo del frame (lo
  paralela que fue la grabación: 1,00 es un hilo ocupado todo el frame) y
  el hilo que más tuvo.
- `in any call of the layer by thread: update, render, presenting, the
  others`: tiempo de pared dentro de cualquier llamada de las de arriba,
  por papel del hilo (al que presenta se le suman su present y su sueño
  del limitador).

Qué queda **fuera** de «dentro de la capa», y por tanto contado como
código del título: las llamadas del runtime de `larp-hle` (archivos y
DirectStorage, mapeo de memoria, esperas, entrada, audio), el manejador de
las guardas (se dice aparte), las consultas al dispositivo y al adaptador,
y lo que hacen los desvíos de `apps/larp` alrededor de funciones del
título. «Dentro» es la superficie D3D12.X marcada, no todo el HLE.

Por qué uno de cada 8: cada método de lista es una llamada (decenas de
miles por frame) y upstream midió que leer el reloj en cada bind era el
4 % de las muestras de los hilos de grabación (`host.rs`, `COARSE_MS`).
En los frames no cronometrados cada llamada paga la lectura de una
bandera; en los cronometrados, dos lecturas de reloj y una suma en un
hueco propio del hilo (sin sumas atómicas compartidas). La línea 3 dice
las llamadas: a unas decenas de nanosegundos cada una se puede estimar lo
que el propio cronometraje añade a esos frames.

### Comprobado, y dónde

En el PC del usuario (RTX 5070 Ti, sin ninguna `LARP_*` en el entorno,
`larp.exe` sin correr), commit `fdef811`:

- `cargo build --release -p larp`: bien, 76 s; ningún aviso nombra
  `framecosts.rs`.
- `cargo test -p larp-gpu --lib framecosts -- --nocapture`: las 4 pruebas
  `ok` (las tres puras y la de hilos, que abre y cierra el handle de un
  hilo real).
- `cargo test --workspace --no-fail-fast`: bien, 51 s (larp 30, larp_core
  23, larp_formats 38, larp_game 61, larp_gpu 132, larp_hle 97,
  larp_loader 3, larp_shader 6; ningún fallo).

La parte pura (texto y aritmética) se ejecutó además en Linux desde una
copia. **Con el juego no se ha ejecutado**: ninguna de las líneas se ha
visto con un frame real.

### Lo que ya dice el log del 6 de diciembre

Leído en el PC del usuario (solo lectura) para situar la medición:

- Con `frame_rate=30` el título pidió 33,333 ms y la mediana fue 33,3 ms:
  ahí el tope era el limitador. A las 21:32 el usuario lo pasó a 60 en el
  menú (el título pidió 16,667 ms) y **la escena cargada siguió a 18-23
  fps** (43,6-54,6 ms, 5.460-5.840 draws, mediana entre presents 45-51
  ms). Es decir, en esa escena el límite no es el limitador: son 45-55 ms
  de verdad.
- Sin tope, «on the GPU» (el hilo que envía parado en un fence) sube a
  8,6-17,4 ms por frame; con el tope a 30 era 0,0. Algo de espera por la
  tarjeta hay, pero no explica el frame.
- `thread placement: ... bound="0-1, 10-13, 22-23" free="0-23"`: los hilos
  del título y los de frame de la capa están atados a **8 de los 24
  procesadores** (los núcleos de rendimiento). El proceso ocupaba unos 8,5
  núcleos jugando. No prueba nada, pero es el primer A/B que hacer:
  `LARP_CORES=free` (tabla de abajo).
- La generación de frames es la propia de la capa sobre NGX (`DLSS frame
  generation: on, 2 generated to each frame of the title (3x)`); ninguna
  línea de Streamline.

### Qué se buscó antes de escribirlo

- `copystat.rs` ya tiene el tiempo de las llamadas de lista por hilo, el
  procesador de los hilos que envían y una «frame account», pero solo en
  el build de diagnóstico y en nivel debug.
- `framewaits.rs` cronometra las llamadas de cola del título y sus
  `Sleep`, y `cardzones.rs` el tiempo de la tarjeta por lo que corrió con
  consultas de timestamp de D3D12: solo con `LARP_CARD_TIMES`, que cambia
  dónde toman timestamps las listas. Por eso no puede ir activo por
  defecto, y por eso **no se añadieron consultas de timestamp**: se saca a
  la luz el reloj de la tarjeta, que corre en todos los builds.
- El panel F9 (`overlay/perf.rs`): fps y ms del título en el último
  segundo, entre paréntesis la tasa presentada con generación de frames,
  los peores 1 % y 0,1 % del último minuto, el porcentaje ocupado de la
  tarjeta (del mismo reloj), los MB copiados y la memoria. No desglosa el
  frame.
- Zonas de Tracy: existen para todo el camino (`submitzones.rs`), pero
  piden el build con el feature `tracy`.

### Lo que responde el código a las preguntas del usuario

**Qué limita hoy los fps.** El título pide su intervalo de frame a la capa
(`frame.rs`, `set_interval`; línea `frame interval: asked by the title`) y
antes de cada present espera el evento de flip; `frame::wait` duerme hasta
el siguiente tic de ese reloj. El intervalo sale del ajuste `frame_rate`
(`larp-game/src/settings.rs`, campo `0x660`, «the frame interval it asks
for and the least step of its game clock»; valores 30, 40 y 60). En el log
del usuario: con `frame_rate=30` el título pidió 33,333 ms; al pasarlo a
60 en el menú pidió 16,667 ms en el acto. Es decir, **con 30 el tope es 30
exacto y lo pone ese sueño**; con 60 el tope es 60 y un frame más largo
que un tic no espera al siguiente (`frame.rs`: una espera por un evento
que ya pasó termina en el acto), así que no hay escalones de 30/20/15.
`desired_fps` no limita nada que se haya encontrado («no reader of it was
found», `settings.rs`). `sync_interval` solo actúa con el tope a 0. Reflex
(`reflex=on`) añade el sueño del driver antes del tick
(`LARP_REFLEX_SLEEP=0` lo quita y deja los marcadores). **Para permitir 40
o más: `frame_rate = 60` (o 40).** Con 30 nunca pasará de 30.

**Series S frente a Series X.** El perfil cambia lo que el título lee como
tipo de consola (`larp-hle/src/modules/xsystem.rs`) y su memoria
(`larp-gpu/src/console.rs`: 7.776 MiB frente a 10 + 3,5 GiB). El título
elige por ese tipo su tamaño de salida: 1920x1080 en S, 3840x2160 en X
(`larp-hle/src/settings/look.rs`, `output_size`; `docs/faq.md`). No se
encontró en el repo nada que diga que el perfil cambie el objetivo de fps
del título: el intervalo sale de `frame_rate` en los dos. Si el título
baja calidad o distancia de dibujado en S por su cuenta, no está descrito
en el código: sin comprobar.

**Generación de frames 3x y los «fps».** Los fps del título de la ventana
y de la línea `host:` cuentan los present **del título** (`Meter::frame`
en `host.rs`), no los frames presentados. Con 3x, por cada frame del
título la capa genera dos y los enseña un hilo propio a pasos iguales del
tiempo de frame del título (`dlssfg.rs`, `pacer`); el present del título
no espera por ellos. 18 fps en el título son unos 54 presentados; el panel
F9 enseña la tasa presentada entre paréntesis (`overlay/perf.rs`,
`PRESENTS`). La generación en uso es la propia de la capa sobre NGX (el
log no tiene ninguna línea de Streamline). Para llegar a «40 fps» de
título hacen falta 25 ms por frame.

**`tearing=false` y el swap chain de 3840x2160.** El tamaño del swap chain
es el del mayor plano que presenta el título, salvo que se fije
(`output_mode.rs`, `for_planes`; se fija con el ajuste `resolution` o
`LARP_RESOLUTION`, que es **el tamaño de salida del título**, no solo el
de la ventana). En S la escena es 1920x1080 pero el título presenta además
un plano de interfaz mayor, y el swap chain sale de 3840x2160. Como es
mayor que el monitor (2560x1600), `host.rs` (`presenter`, `oversized`)
apaga `ALLOW_TEARING`. Lo que cuesta de más en cada present, por el
código: la escena se **dibuja** escalada al back buffer de 4K en vez de
copiarse (`planes::record`), con la interfaz encima, y eso tres veces por
frame del título con 3x; y el sistema reduce 4K al panel. Es trabajo de
GPU pequeño por present, pero **no está medido**; está dentro de «the card
had work of ours queued» y de «the swap chain's Present». No hay un ajuste
que cambie solo el swap chain sin cambiar la salida del título.

**Dónde corren los hilos.** No se preguntó, pero pesa: con `LARP_CORES`
sin definir (`fast`) los hilos del título y los hilos de frame de la capa
se atan a los núcleos «mejores» del host (`larp-hle/src/modules/placement.rs`):
en el Core Ultra 9 275HX del usuario, 8 procesadores de 24 (`bound="0-1,
10-13, 22-23"` en su log). El título reparte sus hilos pensando en 14
procesadores de consola. Es un interruptor que
ya existe (`LARP_CORES=free` no ata nada) y no cambia la imagen: entra en
la tabla de abajo.

### Tabla de decisión

Leer las tres líneas `over the run's frames of 50 ms or longer` (y las de
cinco segundos de una escena lenta). Primero, que el tope no sea el
limitador: `frame_rate = 60`.

| Lo que digan las líneas | Diagnóstico | Paso siguiente | Qué puede dar, siendo realistas |
|---|---|---|---|
| `waits for a frame event asleep` de varios ms y el frame igual al intervalo | Manda el limitador | `frame_rate = 60` | Hasta el límite siguiente; con 30 no hay nada que ganar |
| `card had work of ours queued` cerca del 100 % del frame, y ningún hilo cerca del tiempo del frame en procesador | Manda la GPU | Una sesión con `LARP_CARD_TIMES=1` (ya existe) para ver qué pases; probar generación 2x y apagada, modo de DLSS, y `resolution = 1920x1080` para un swap chain del tamaño de la escena; vigilar `card memory: the use passed the budget` (11,1-11,5 de 10,9 GB ya pasó una vez por sesión) | Lo que permita bajar la carga de la tarjeta sin tocar calidad: poco. La tarjeta iba al 58-77 % y 52-78 W de 85, así que este caso no es el esperado |
| `list state and draws` + `other list calls` en el hilo más cargado (`on the busiest`) o en el de render (`in any call of the layer by thread: render`) son buena parte del procesador de ese hilo, y ese hilo está cerca del tiempo del frame | Manda la grabación de la capa | Perfil con el build `tracy` de la ruta por draw (`draw.rs`: tablas de descriptores, estado, petición de pipeline) y optimizar con interruptor A/B lo que salga | Proporcional: si la capa es 30 de 54 ms en ese hilo, reducirla a la mitad da unos 39 ms (25 fps). 40 fps exigirían quitarla casi entera |
| `the title's ExecuteCommandLists` + `its present` cerca del tiempo del frame y `presenting` alto en procesador | Manda el hilo que envía | Mirar `submissions: preparing` y las líneas de la fase 2 (`title memory's copies over the run`); si es `its present` y `the swap chain's Present`, el swap chain mayor que el monitor y los tres present por frame | Lo que pese «preparing» (hoy 4-6 ms de 54: poco) |
| El hilo de actualización o el de render gastan en procesador casi el frame entero y la capa es poca parte de ello (`update`/`render` de la línea 3 pequeños frente a los de la línea 2) | Manda el código del título | Nada en la capa lo acelera. Probar `LARP_CORES=free` y `title` (dónde corren sus hilos); bajar draws con ajustes del título cambia la imagen | **El suelo.** El build de upstream del usuario, con tope a 60, dio una mediana de 30,7 fps en juego: es coherente con este caso |
| El proceso gasta muchos núcleos (`the process` de varias veces el frame) pero ningún hilo llega al frame, la tarjeta no está llena y el limitador no duerme | Los hilos del título se esperan entre sí, o compiten por núcleos | `LARP_CORES=free` frente al valor por defecto (misma escena, comparar `times between presents`); una sesión con `LARP_CARD_TIMES=1` da `the title's own Sleep calls` (esperas activas del título) | Desconocido: si era reparto de núcleos, puede ser mucho; si son esperas del título, nada |

El caso honesto: el código de la consola corre nativo y la capa no lo
puede acelerar. Si las líneas dicen que el hilo de actualización o el de
render del título están ocupados todo el frame en su propio código, 40 fps
con esta escena y este perfil no dependen de la capa.

### Qué mandar de la siguiente sesión

Con `frame_rate = 60` y una escena de las lentas (un par de minutos):

- las tres últimas líneas `frame costs per frame over the run (...)` y las
  tres últimas `frame costs per frame over the run's frames of 50 ms or
  longer (...)`;
- de la escena lenta, dos o tres grupos de `frame costs per frame since
  the last such line` con su línea `host: N fps` de al lado;
- la última `times between presents over the run`;
- la línea `thread placement:` del arranque y las `frame interval: asked
  by the title`;
- si se prueba `LARP_CORES=free` o `LARP_FRAME_COSTS=0`: lo mismo de esa
  sesión, misma escena.

No se hizo, y por qué:

- Ningún arreglo: nada de lo leído es a la vez costoso con certeza y
  demostrablemente idéntico sin el juego.
- Consultas de timestamp propias por frame: arriba. La GPU por pases ya
  existe (`LARP_CARD_TIMES`).
- Separar el tiempo de GPU de DLSS y de la generación de frames: van por
  las mismas colas; `LARP_CARD_TIMES` nombra los trabajos de la capa.
- Marcar las llamadas de `larp-hle` (archivos, memoria, esperas): son
  cientos de puntos de entrada y la mayoría no las hacen los hilos del
  frame; quedan contadas como código del título, y se dice.
- Cronometrar todas las llamadas en todos los frames: el coste no se pudo
  demostrar despreciable a 6.000 draws; `LARP_FRAME_COSTS=all` lo hace.
- Envolver las tablas de métodos con un trampolín genérico: pediría
  ensamblador por firma; se marcó cada función con una línea.
- Tiempo de procesador por ciclos (`QueryThreadCycleTime`): más fino, pero
  pasar ciclos a tiempo no está garantizado; se usa la contabilidad del
  sistema y se promedia.
- Cambiar `LARP_CORES`, el tope o el tamaño del swap chain: son decisiones
  que la medición tiene que justificar.

Sin comprobar:

- Todo con el título: las líneas no se han visto con un frame real.
- Lo que añade el cronometraje a los frames cronometrados, y que el
  conjunto no mueva `times between presents`.
- Que los papeles (update, render, presenting) caigan en hilos distintos
  como dice el código de los ganchos; fuera del juego (menú, carga) el
  tick no corre y sale 0.
- El paso real de `GetThreadTimes` en el PC del usuario.
- Wine/vkd3d-proton: solo Windows.

## Fase 9: al día con upstream (v1.2.0), lo de Linux que le falta a su `main`, y una semilla dentro del build

El encargo: «unificar con el fork para tener siempre lo último», sin
perder lo que el fork había ganado. Tres cosas: mezclar upstream, decidir
qué hacer con su rama `linux-test` (de la que sale su versión de Linux), y
que la próxima vez cueste poco. Después se añadió una cuarta: incluir una
lista semilla en el build.

**Nada de esta fase se ha ejecutado con el juego.**

### Qué se mezcló

`main` lleva ahora la punta de `upstream/main`: `v1.2.0` (`05e5f00`) más
los 9 commits que vinieron detrás, **129 commits** en dos merges (`80ddb3b`,
127; `f893521`, 2). Se tomó la punta y no la etiqueta porque lo que hay
después de `v1.2.0` son cuatro notas en los documentos, un arreglo de los
gatillos (#1617), dos aceleraciones cerradas en sí mismas y con sus
pruebas (#1587, el barrido de las guardas de `watch.rs`; #1576, la cola de
vistas liberadas) y dos líneas más para `LARP_CARD_TIMES` (#1613, #1615).
Ninguno es la primera mitad de algo.

| Conflicto | Qué tenía cada lado | Cómo quedó |
|---|---|---|
| `pipeline/make.rs`, `pipeline/created.rs`: la lista `drawn-pipelines.txt` | Upstream hizo suya la idea de la fase 1 (`0ef11a7`, `LARP_KEEP_DRAWN_PIPELINES`) con **el mismo nombre de archivo y otro formato**: una clave por línea, se añade al final, se conservan todos los de la lista pesen lo que pesen, y se deja de conservar si a Windows le quedan menos de 4 GiB de commit. La del fork: clave y bytes del blob, los de la última ejecución primero, dentro de un presupuesto (`LARP_PIPELINE_KEEP_MB`); las fases 5 y 7 reparten ese presupuesto por esos bytes | **Queda la del fork; la de upstream no se tomó** (su lista, su guarda de commit y su prueba del archivo de claves). No es «lo mismo o mejor» por las pruebas del fork: no tiene orden, ni tamaños, ni tope; y dos escritores de un mismo archivo con dos formatos no pueden convivir. Sí se respeta su interruptor: `LARP_KEEP_DRAWN_PIPELINES=0` equivale a `LARP_PIPELINE_KEEP_MB=0` |
| `pipeline/make.rs`: `Pending::make` | Upstream: `keep_graphics_pipelines` (#915, opcional, para PCs de 64 GB: conserva todos los pipelines gráficos) y dos funciones nuevas (`release_if_unasked`, `needs_blob_only`). Fork: conservar los pedidos por ejecuciones anteriores, las variantes y lo creado por adelantado | Las dos cosas. Con `keep_graphics_pipelines` activo se conserva también lo que el presupuesto soltaría. Las dos funciones son las de upstream; la primera mira además, bajo el cerrojo de la cola, si el pipeline está pedido por ejecuciones anteriores (sin eso se podía soltar uno recién marcado) |
| `pipeline/make.rs`: `ready()` | Upstream (#1277, `8a945e6`): con `LARP_PIPELINE_WAIT_MS` puesto, una variante de máscara de quad no gasta espera (se dibuja con el pipeline base). Fork: `LARP_PIPELINE_QUAD_WAIT=0`, las cuentas de la fase 6 y 7 | Las dos. El interruptor del fork se pregunta primero y no cambia; lo de upstream solo actúa con su variable puesta |
| `pipeline/make.rs`: `listed()` | Upstream (#1240): la lista de creaciones se recorre registro a registro (`visit_list`) en vez de cargarla entera. Fork: el plan del arranque (lista, semilla, variantes) | El plan del fork, recorriendo como upstream. Las dos pruebas del fork que leían la lista entera usan `visit_list` |
| `pipeline/make.rs`: lo demás de upstream | `LARP_PRELOAD` solo con `1/on/true/yes` (#1036, #1438), el último subobjeto sin relleno (#911), el panel de progreso ensanchado | Tomado tal cual |
| `host.rs` | Upstream: `merge_release_ranges`, y movió la línea de Reflex. Fork: las líneas de la ejecución, los costes de frame, la memoria de la tarjeta, el adaptador de pruebas | Las dos. Los costes de frame toman sus cuentas después de leer la ocupación de la tarjeta; la línea de Reflex queda donde upstream la puso |
| `watch.rs` (#1587) | Upstream rehízo el barrido de las guardas (`guard_view_locked`, que ya no conoce el rango en bytes). Fork: contadores | La lógica de upstream intacta. La cuenta de guardados y sus bytes pasa a `guard()`, que sí conoce el rango. `watch/journal_tests.rs` no necesitó cambios |
| `reflex.rs` | Upstream sacó la cuenta del sueño a `slept()`. Fork: lo sumaba a los costes de frame | La suma del fork, dentro de `slept()` |
| `docs/environment-variables.md` | Filas de los dos | Las de los dos; la de `LARP_KEEP_DRAWN_PIPELINES` dice lo que hace aquí |

Lo que el fork había traído por adelantado: `linux/*` y las tres fuentes
de `shaders/replace` siguen sin estar en el `main` de upstream (solo en
`linux-test`), así que no hay duplicados; los dos cherry-picks (`f41cf45`,
`56d48d4`) ya están en upstream y el merge los reconoció. Lo quitado sigue
quitado: `LARP_FMA_LEGACY` no existe (`crates/larp-shader/src` es el de
upstream más lo de abajo), `LARP_TEXTURE_DETILE_GPU_MB` y
`LARP_PIPELINE_AHEAD` siguen apagados por defecto.

`.github/workflows/build.yml` no cambió: upstream compila los shaders de
sustitución en paralelo (`LARP_DXC_JOBS`) pero produce lo mismo. Ahora son
**247 archivos** en `target/shader-replace` (87 fuentes en dos tamaños de
heap, los 2 `-Od`, 64 `.views` y 7 `.interface`): upstream añadió una
fuente (`1aa247ed3653b616`), y 247 es lo que trae su versión de Linux.

### La rama `linux-test` de upstream

Su versión de Linux no sale de `main` sino de `linux-test` (`7578ad3`):
`v1.2.0` más unas 870 líneas en `crates`. Se leyó entera. **Es mixta**: una
parte solo actúa bajo Wine o según la tarjeta, y otra cambia el
comportamiento en todos los PCs, también en el de Windows con NVIDIA. Por
eso **no se mezcló la rama**; se trajo a mano lo primero (commit `250c4be`)
y lo segundo se dejó fuera.

| Traído de `linux-test` | Qué lo selecciona | Efecto en Windows con NVIDIA |
|---|---|---|
| `emit/lower.rs`, `half_sum`: una suma de onda de floats de 16 bits se traduce también donde no todos los carriles corren, **en un host de ondas de 64** (los carriles ausentes cuentan +0, como en la consola). En el PC de Linux (`wave lanes min=32 max=64`) `main` no traducía dos programas de cómputo del título (`a26a38d6...`, `b22a16a1...`: «does not translate ... a wave sum of 16-bit floats where not every lane runs») y **tiraba sus dispatches** | El tamaño de onda del host, al traducir: solo `(None, Some(64))` con programa de onda 64. En un host de ondas de 32 (NVIDIA rechaza `WaveSize(64)`, `lower.rs`) sigue rechazándose como antes | Ninguno. Donde todos los carriles corren, las llamadas al constructor son las de `main` y en su orden (único cambio sobre el texto de `linux-test`: sus tres constantes se crean antes solo en el camino nuevo), así que un módulo que ya traducía tiene los mismos bytes. Comprobado: las 745 traducciones de la prueba `dxil_spirv` (1.490 contenedores) salen idénticas byte a byte con y sin el cambio |
| `sparse.rs`: `LARP_WINE_NO_SPARSE` activo por defecto bajo Wine solo si la tarjeta **no** es AMD (el fallo que rodea es del driver de NVIDIA). En el PC de Linux salía el aviso `no reserved buffers (NVIDIA GPU VA mapping crash under Wine)` con una AMD | Wine y el fabricante del adaptador | Ninguno (no es Wine) |
| `watch.rs`: `LARP_GUARD_HOT` sin definir bajo Wine deja un bloque caliente 1,75 frames (20 a 200 ms) en vez de 20 ms fijos | Wine | Ninguno: fuera de Wine sigue apagado |
| `make.rs`: el prepass de cristal rompible se deja fuera en AMD solo en Windows nativo (el fallo es de `amdxc64`), no bajo Wine | Wine y el fabricante | Ninguno |
| `larp-hle/settings.rs`: `LARP_UPSCALER_SCALE` admite el nombre de una opción (`balanced`). `linux/run.sh` lo pone así y el exe de `main` decía `is not a value this option takes` | La variable | Ninguno si no se pone con un nombre |
| El consejero de arranque no se ejecuta bajo Wine; `rt.rs` nombra `d3dcompiler_47` si un pase propio no compila ahí | Wine | Ninguno |

Los scripts de `linux/` del fork ya eran los de la punta de `linux-test`
(más `play.sh`, propio): scripts y exe quedan a la par.

Que el camino nuevo de `half_sum` traduce **bien** no tiene prueba aquí:
solo corre en un host de ondas de 64 y con programas del título. Es el
código con el que upstream publica su versión de Linux.

### Qué recibe cada PC

- **Windows (RTX 5070 Ti, NVIDIA):** upstream `v1.2.0` y lo que vino
  detrás, con todas las fases del fork. De `linux-test`, nada que actúe
  ahí. Primer arranque: traduce y compila todo de nuevo (abajo).
- **Linux (RX 9060 XT, RADV, Proton):** lo mismo, más lo de la tabla de
  arriba. Debería dejar de tirar los dispatches de los dos programas que
  no traducían y volver a usar búferes reservados. Frente a la versión de
  Linux de upstream le falta lo de «No se hizo» (abajo): nada de eso es
  específico de una AMD dedicada bajo RADV, salvo quizá la cadencia del
  barrido y la barrera de `rt.rs`.

### Una semilla dentro del build

La fase 7 dejó la semilla como un archivo que había que llevar a mano y
dijo que distribuirla era decisión del usuario. **El usuario decidió
incluirla en el fork** (su respuesta, transmitida por la sesión
coordinadora: «Sí, incluirla en el fork»). El motivo: la primera sesión
del PC de Linux, con el historial vacío, hizo 1.528 pipelines en su primer
draw (12,1 s de esperas).

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| El build lleva una semilla (`crates/larp-core/seed/pipeline-seed.txt`, con `include_str!`). El arranque la lee si no hay `pipeline-seed.txt` junto a `larp.exe` y `LARP_PIPELINE_SEED` no nombra ninguna. Orden: el archivo que nombra la variable; si no, el de junto al exe; si no, la de dentro. Todo lo demás es la fase 7: va detrás de las listas propias, dentro del presupuesto, y no se copia a ellas | `LARP_PIPELINE_SEED=0` no lee ninguna (el de siempre) | Linux, en cada push: `the_built_in_seed_is_a_seed_with_no_line_passed_over` (el archivo es una semilla, sin ninguna línea que no sea clave y tamaño, y es exactamente lo que escribe el exportador: no se puede cometer otra cosa bajo ese nombre). Las pruebas de `larp-gpu` no leen la semilla de dentro (sus instalaciones no tienen más listas que las suyas) | La línea `pipelines: the seed list (built into the executable) names N ...; X and Y of them are not in this install's own lists, and Z of those are made now ...` y, en la primera sesión de una instalación nueva, `first asks ... found theirs made / not made` |

- **Qué contiene:** claves y tamaños, nada más. Una clave son 32 dígitos
  hexadecimales de un hash sobre los hashes de los contenedores de los
  shaders de un pipeline y su estado gráfico (`make::key_of`); un tamaño
  es la longitud del blob de un driver. No hay bytes del título.
  `.larp-root` prohíbe meter en el árbol lo derivado de los archivos del
  juego; los hashes de sus shaders ya dan nombre a los archivos de
  `shaders/replace`. `larp pipeline-seed` sigue negándose a escribir dentro
  del clon: poner ahí una lista es un acto deliberado.
- **Cómo se renueva:** el usuario juega; en ese PC, `python3
  tools/merge-seeds.py <salida fuera del clon>
  crates/larp-core/seed/pipeline-seed.txt <caché>/pipelines` une la semilla
  cometida con las dos listas de esa instalación (solo claves y tamaños;
  cualquier otra línea se cuenta y se deja fuera) y dice cuántas claves
  tiene cada entrada, cuántas solo ella y cuántas comparten; se copia el
  resultado sobre `crates/larp-core/seed/pipeline-seed.txt` y se comete. La
  prueba de arriba falla si el archivo no es una semilla limpia. (`larp.exe
  pipeline-seed` sigue sirviendo para sacar la de una instalación sola.)
- **Series S y Series X.** El usuario pidió que la semilla sirva en los dos
  perfiles («la idea no es compartir entre ordenadores sino la fluidez»).
  El historial de Windows se jugó como Series S y el de Linux como Series
  X. Lo que dice el código: la clave de un pipeline **no lleva el perfil**;
  es un hash de los hashes de los contenedores de sus shaders y de su
  estado gráfico (`make::key_of`), y la de su variante sale de ella
  (`quad_key`). El perfil cambia lo que el título lee como tipo de consola
  y su memoria (`larp-hle/src/modules/xsystem.rs`, `larp-gpu/src/console.rs`);
  si con eso el título crea sus pipelines con otros shaders u otro estado,
  las claves serán otras, y eso **no está en el repo: lo decide el
  título**. Se resuelve de forma que sirva en los dos casos:
  - La semilla cometida une las listas de los dos PCs
    (`tools/merge-seeds.py`), tomando de cada una por turno: si las claves
    son las mismas, es una lista más larga; si no, lleva las de los dos
    perfiles, y un arranque que solo tenga sitio para una parte toma de los
    dos por igual. La salida de la herramienta dice cuántas comparten: es
    la medida de si los perfiles comparten claves.
    **Medido al cometerla:** el PC de Linux (Series X) aportó 2.310
    pipelines dibujados y 241 con variante; el de Windows (Series S), 2.789
    y 321. **Comparten 1.848 y 216**; solo en Linux 462 y 25, solo en
    Windows 941 y 105. Es decir, el 80 % de lo dibujado como Series X en
    una AMD bajo Linux tiene la misma clave que lo dibujado como Series S
    en una NVIDIA bajo Windows: **las claves no son por perfil** (ni por
    tarjeta). Lo que no coincide puede ser del perfil o simplemente de
    sitios distintos del juego; las listas no lo distinguen. La semilla
    cometida (`bf1c148`) tiene 3.251 dibujados (276 MB de blobs por sus
    tamaños) y 346 con variante. Para engordar la parte más fina, la de
    Series X: jugar en ese perfil y repetir el paso de arriba.
  - El historial propio de una instalación ya acumula el perfil que se
    juegue: `drawn-pipelines.txt` admite 32.768 líneas (un perfil lleva
    unas 2.600 tras varias sesiones) y pone primero lo de la última
    ejecución, así que el perfil recién jugado va delante. La lista de
    creaciones tampoco es por perfil: el arranque crea las de todos los
    perfiles jugados y conserva, dentro del presupuesto, las que algún draw
    pidió. No hay nada en cómo se aplican las listas que impida encontrar
    hecho en su primer draw un pipeline conservado o de la semilla en un
    perfil u otro: se buscan por clave.
  - El límite es el presupuesto (`LARP_PIPELINE_KEEP_MB`, 512): la lista de
    Windows eran 203 MB; dos perfiles con claves distintas serían unos 400
    y aún caben, pero dejan menos sitio a las variantes. Si la línea del
    arranque `pipelines: of N graphics pipelines the draws of earlier runs
    asked for ...; the other M did not fit` dice que M no es 0, subir
    `LARP_PIPELINE_KEEP_MB` (cada MB es memoria del proceso).

### Estar al día a partir de ahora

`tools/sync-upstream.sh` (bash): trae `upstream` con sus etiquetas y dice
cuántos commits va `main` por detrás, qué etiquetas no tiene, si la
actualización es «FULL» para la caché de shaders (la regla de upstream:
cambió algo en `crates/larp-shader`, `shader_cache.rs` o `shaders` desde el
último merge), en qué archivos se pararía un merge (un merge de prueba en
memoria, `git merge-tree --write-tree`) y qué tiene `linux-test` sobre
`main`. **No mezcla ni toca el árbol de trabajo.** Probado: sobre el
commit anterior al merge nombra los seis archivos en que el merge real se
paró.

El merge no se automatiza a propósito. Upstream trabaja en el mismo
código que las fases 1, 5, 6 y 7 (esta vez rehízo la lista de pipelines
dibujados con el mismo nombre de archivo); cada conflicto ahí es elegir
entre dos comportamientos, y lo tiene que decidir una persona o un agente
que lea los dos lados. Lo mismo con `linux-test`: cada vez hay que mirar
qué de lo nuevo actúa solo bajo Wine.

### Qué verá el usuario al actualizar

1. **El primer arranque traduce y compila todo de nuevo, en los dos PCs.**
   Upstream cambió el traductor (unas 4.900 líneas) y marca `v1.2.0` como
   «Shader Cache Impact: FULL»: la clave de la caché de traducciones
   cambia y, con ella, los nombres de los blobs. No hay que borrar nada.
   **Son horas, no minutos** (abajo, «Lo primero que se vio con el
   juego»): en Linux se midieron de 2,7 a 5,3 pipelines por segundo, de 4
   a 8 horas para los 88.000; en Windows, por el ritmo de la fase 6, cerca
   de 2 horas. Una vez. Si se corta, el siguiente arranque sigue.
2. Los arranques siguientes, como antes (34,9 s medidos en Windows).
3. En Linux deberían desaparecer del log los dos `shader: does not
   translate ... a wave sum of 16-bit floats`, sus `dispatch: dropped, no
   host pipeline`, el aviso de `LARP_UPSCALER_SCALE` y el de
   `LARP_WINE_NO_SPARSE`.
4. Una instalación sin historial lee la semilla de dentro del build.

**Qué mirar primero (regresiones de imagen):** lo mismo que tras la fase
6. En Windows, el pelo al sol y las luces y sombras en bloques, en el
mismo sitio y hora de siempre: el traductor es el de upstream `v1.2.0`, no
el que el usuario validó. En Linux, además, lo que dibujen los dos
programas que antes se tiraban (no se sabe qué son: ninguna línea los
nombra más que por su hash) y cualquier cosa rara en geometría lejana o
trazado de rayos (vuelven los búferes reservados).

**Qué mandar:** de los dos PCs, del primer arranque y de una sesión:

- la hora de la primera línea del log y la de `pipelines: every queued one
  is made, the title gets its input ...` (lo que tardó), con esa línea
  entera;
- `shader replacements: folder read ... usable=N ...`;
- `pipelines: the seed list (...) names ...` y `pipelines: of N graphics
  pipelines the draws of earlier runs asked for ...`;
- las últimas `pipelines asked for by draws and dispatches this run`,
  `pipelines made by the title's threads in play`, `quad mask variants
  made at the start`, `hitch: ... this run` y `times between presents over
  the run`;
- cualquier línea `does not translate`, `dispatch: dropped`, `host
  pipeline: refused` y todos los WARN y ERROR;
- de Linux: `host device: wave lanes`, la línea de `LARP_WINE_NO_SPARSE`
  si sale, y `guards: hot blocks rest unguarded ...`.

No se hizo, y por qué:

- **Mezclar `linux-test` entera.** Lo que cambia el comportamiento en
  todos los PCs sin nada que lo seleccione por plataforma se dejó fuera:
  la lección de este fork es que un cambio sin verificar rompió la imagen
  en el PC de NVIDIA. En concreto:
  - `dlssfg.rs`: el ritmo de la generación de frames de DLSS espera por
    eventos de fence. Solo actúa con DLSS, es decir, en el PC de Windows,
    y no aporta nada al de Linux (FSR).
  - `host.rs`: el barrido de recursos soltados pasa a cada segundo sin
    esperar a la tarjeta (lo anterior, con `LARP_SWEEP_SETTLE=1`). Toca lo
    mismo que `5b29228`, candidato de los bloques de la fase 6.
  - `rt.rs`: una barrera de UAV más, sobre el búfer de cuentas, antes de
    cada dispatch de los pases de trazado de rayos. Es la dirección
    prudente (ordena más, no menos) y podría importar en Linux: **si en
    Linux hay defectos en sombras o reflejos trazados, es lo primero que
    traer**, junto con el barrido.
  - La familia UMA (gráfica integrada: copias pequeñas en la cola gráfica,
    menos hilos, tres back buffers, `LARP_UMA*`): unas 300 líneas en el
    camino de envío de `host.rs`. Ninguno de los dos PCs es UMA.
  - `LARP_DEFER_CACHED_COMPUTE`, `LARP_NATIVE_SHADERS`, `frame_rate` de
    120 y 240, `LARP_SWAP_BUFFERS`: opcionales, sin uso en los scripts.
  - `shader_replace.rs`, elegir la variante de heap ancho: con la carpeta
    completa que produce este build (cada `.dxil` con su gemelo de
    `heap-2097152`) no cambia nada.
  - El contenedor de un shader como `Arc<[u8]>`: sin efecto.
- **La forma de upstream de conservar los pipelines dibujados**
  (`LARP_KEEP_DRAWN_PIPELINES`): arriba. Lo que se pierde frente a
  upstream: su guarda de commit (deja de conservar con menos de 4 GiB
  libres). Aquí lo conservado está acotado por el presupuesto (512 MB),
  no por la memoria libre.
- Automatizar el merge: arriba.
- Una semilla por perfil de consola, o que el arranque sepa de qué perfil
  es cada clave: la clave no lo dice y el título no anuncia qué va a
  crear; una sola lista con las de los dos sirve a los dos.
- Una prueba del camino nuevo de `half_sum`: pide un programa de consola
  con esa forma exacta y un host de ondas de 64; WARP y la tarjeta de
  Windows no lo ejecutarían.

### Comprobado, y dónde

| Qué | Dónde | Resultado |
|---|---|---|
| Compila para Windows; pruebas de `larp-shader`, `larp-formats`, `larp-core`; el oráculo de LLVM y `dxil_spirv` con sus listas aceptadas **sin cambios** (`known.txt` de los dos y `ONE_OPCODE_FLOOR` como estaban) | El contenedor de Linux de esta sesión, antes de cada push | Bien. Un solo aviso del compilador, de upstream (`apps/larp/src/host_name.rs`, campo `renamed`) |
| El cambio de `half_sum` no altera ningún módulo que ya traducía | Aquí: los 1.490 contenedores de la prueba `dxil_spirv`, con y sin el cambio | Idénticos byte a byte |
| Build release y de diagnóstico, paquete (247 archivos esperados y presentes), pruebas de Windows sin dispositivo (`larp_gpu` 200, entre ellas las dos de `watch/journal_tests.rs` y las de #1587) y sobre el adaptador por software: las cinco del dispositivo, pipelines conservados (fase 1 y 6), creados por adelantado (fase 5), variantes y semilla (fase 7), detile en la tarjeta (fase 4) | GitHub, ejecución 47711548914, commit `d5083fa` | Los cuatro jobs en verde |
| `cargo build --release -p larp` (177 s, con el juego abierto en un menú); `cargo test --workspace --no-fail-fast` (larp 41, larp_core 25, larp_formats 38, larp_game 61, larp_gpu 200, larp_hle 161, larp_loader 5, larp_shader 48; ningún fallo); en la tarjeta real, cada una en su proceso: las cinco del dispositivo con `LARP_TEXTURE_DETILE_GPU_MB=128` (`5 passed`), y con `LARP_SHADER_REPLACE=0` la de pipelines conservados, la de creados por adelantado y la de variantes y semilla (`ok` las tres) | PC de Windows (RTX 5070 Ti, sin `LARP_WARP*`), commit `cad10ad` | Bien. `target\shader-replace`: 247 archivos, 158 en el nivel superior |
| `./linux/build.sh` (137 s, 87 shaders de sustitución, 247 archivos, 158 arriba); `./linux/run.sh --dry-run`: salida 0, `0 missing`, `shader replacements: folder read ... usable=87 with_structure_views=64 with_interface=7 refused=0`, ningún WARN de la capa; el aviso de `LARP_UPSCALER_SCALE` ya no sale | PC de Linux, commit `cad10ad` | Bien. El ensayo no llega a crear el dispositivo: no dice nada de `LARP_WINE_NO_SPARSE` ni de las traducciones |
| La semilla: la prueba de `larp-core` en los dos PCs al cometerla; y en el arranque real de Linux la línea `pipelines: the seed list (built into the executable) names 2310 ... (0 of its lines passed over); 0 and 0 of them are not in this install's own lists` (esa instalación ya tenía todo lo que la semilla llevaba entonces) | Los dos PCs | Bien |

Los commits de después de `cad10ad` solo cambian el archivo de la semilla
(`bf1c148`) y documentos: no se volvieron a compilar en los PCs. La
ejecución de GitHub de `bf1c148` (47713288594) estaba en curso al cerrar
este texto; su resultado está en el informe de entrega.

### Lo primero que se vio con el juego: el primer arranque son horas, no minutos

El usuario arrancó el título en Linux con el build de `cad10ad` mientras
se cerraba la fase. Leído de su log por la sesión de ese PC (solo
lectura), a los 5 minutos:

- `pipelines: those of the title's creations in earlier runs are queued
  listed=88517 queued=88517 quad_mask_variants=247
  quad_mask_variants_made_ahead=1964`.
- La cola bajó de 83.955 a 82.357 en 302 s: **5,3 pipelines por segundo, y
  2,7 en el último minuto**, con los 12 hilos de trabajo ocupados (1.167 %
  de procesador). A ese ritmo, los 82.000 que quedaban son **entre 4 y 8
  horas**. El arranque en frío anterior de ese PC había hecho 58.639 en
  252 s (232 por segundo).
- Ningún `does not translate`, ningún `dispatch: dropped`, ningún aviso de
  `LARP_WINE_NO_SPARSE` ni de `LARP_UPSCALER_SCALE` hasta ese momento (el
  juego seguía en el menú, sin dibujar el mundo).

**No se sabe por qué es 50 veces más lento que el arranque en frío
anterior.** Lo que encaja, sin comprobar: entonces el driver ya tenía
compilado ese mismo código (la caché de shaders de Mesa, de una instalación
anterior con el traductor viejo) y ahora cada pipeline es una compilación
de verdad, porque el traductor nuevo escribe otro DXIL. En Windows el
único dato comparable es el de la fase 6: 10.077 compilaciones de verdad en
13 minutos, 13 por segundo; con 88.000 serían **cerca de 2 horas**. No se
descarta que algo del merge lo haga más lento de lo que sería con el build
de upstream; no hay con qué compararlo sin una medida de su `v1.2.0` en el
mismo PC.

Qué hacer mientras tanto: dejarlo terminar una vez (el título espera en el
menú; si se cierra, lo compilado queda en disco y el siguiente arranque
sigue desde ahí). `LARP_PRELOAD=1` hace ese arranque y sale solo al
terminar, sin esperar a nadie; `LARP_PRELOAD_THREADS=max` usa todos los
procesadores. Y mandar la hora de la primera línea y la de `every queued
one is made`: es el número que falta.

Sin comprobar:

- **Todo con el título**, en los dos PCs: la imagen con el traductor de
  upstream `v1.2.0`, cuánto tarda el primer arranque, que los dos
  programas de Linux se vean bien ahora que traducen, y el efecto de la
  semilla en una instalación nueva.
- El camino nuevo de `half_sum`, fuera de que compila y de que no cambia
  ningún módulo del corpus.
- `keep_graphics_pipelines` (el opcional de upstream para 64 GB) junto
  con las fases del fork: compila y sus pruebas unitarias pasan; no se
  ejecutó con ningún dispositivo.
- Una semilla hecha como Series S en una ejecución como Series X.

## Fase 10: el camino Vulkan, decidido desde el código, y su sonda

El usuario pidió dejar una versión estable aparte (rama `stable-2026-12-07`
en `638c4ac`) y empezar a quitar la capa intermedia de Linux
(vkd3d-proton) haciendo que `larp` hable Vulkan. Esta fase **no dibuja
nada por Vulkan**: decide la arquitectura con evidencia, deja la sonda que
la comprueba en los dos PCs y un plan por etapas. Todo está en
`docs/vulkan.md`; aquí va el resumen en la forma de las demás fases.
**Nada del camino D3D12 cambió, y `crates/larp-shader/src` no se tocó:
nadie retraduce por esta fase.**

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| `larp vulkan-probe` (`apps/larp/src/vulkanprobe.rs`): abre `vulkan-1.dll`, dice de cada tarjeta el driver, 59 extensiones y 121 características del inventario de `docs/vulkan.md`, límites, memoria y colas; crea un dispositivo con lo que hay; pregunta por arrays de 2^21 descriptores escritos estando enlazados; señala y espera un semáforo de línea de tiempo. Antes crea un dispositivo D3D12 y lo deja vivo, y al final comprueba que sigue funcionando (`--no-d3d12` lo omite) | ninguno: es un subcomando. No lo ejecuta nada de la capa | PC de Windows (RTX 5070 Ti, driver 621.47) y PC de Linux (RX 9060 XT, RADV de Mesa 26.3.1, bajo Proton), commit `22f7921`: código 0 en los dos, con y sin `--no-d3d12`, ninguna línea `FAILED`. Salidas completas en `docs/vulkan-probe/`. Compilado con MSVC en el PC de Windows (72 s) y con `cargo-xwin` en el de Linux (35 s), sin avisos nuevos; `tools/check-windows.sh` y las pruebas de Linux aquí. **GitHub no lo ha compilado ni probado**: Actions está desactivado en el fork (`Actions has been disabled for this repository`), y ya no se ejecutó nada para `638c4ac`, el commit anterior a esta fase | nada |
| `linux/run.sh --vulkan-probe`: ejecuta la sonda bajo Proton en el prefijo y con el entorno del título, en vez del título; escribe `vulkan-probe.log` y no toca `play.log` | la opción | PC de Linux: las dos ejecuciones de arriba | nada |
| `docs/vulkan.md`: la decisión (backend de Vulkan dentro del mismo exe de Windows; no un ejecutable nativo), el inventario de cómo `larp-gpu` toca al host, el mapa D3D12 → Vulkan con las referencias a vkd3d-proton y lo que anuncia cada tarjeta, la decisión de shaders (DXIL → dxil-spirv como biblioteca primero), el techo de la ganancia y el plan por etapas | — | Las cifras del inventario salen de contar el árbol en `638c4ac`; las de vkd3d-proton, de su commit `16ff748b`; las de las tarjetas, de la sonda | La etapa 0b del plan: un perfil por módulo en el PC de Linux que diga cuánto de la CPU del frame es de vkd3d-proton |

Dependencia nueva, solo de `apps/larp`: `ash` 0.38.0+1.3.281 (MIT o
Apache-2.0), sin `libloading`. `apps/larp` usa además el crate `windows`
del workspace (ya lo compilaba `larp-gpu`) para el dispositivo D3D12 de la
sonda.

Lo que la sonda estableció:

- Un proceso de Windows bajo el Proton del usuario carga `vulkan-1.dll`, ve
  la RX 9060 XT por RADV y crea un dispositivo con todo lo que la capa
  necesitaría; en RADV no falta nada de lo que la capa usa hoy.
- Un dispositivo D3D12 y uno de Vulkan conviven en el mismo proceso, en los
  dos PCs (bajo Proton el de D3D12 es el de vkd3d-proton).
- Diferencias que el diseño tiene que absorber: NVIDIA declara 1.048.576
  descriptores por conjunto (como su tope de heap en D3D12), ondas de 32
  fijas y búferes alineados a 16 bytes; RADV no tiene formatos D24.

No se hizo, y por qué (detalle en `docs/vulkan.md`, sección 8):

- **La primera pieza que dibuja por Vulkan** (`LARP_HOST_API=vulkan`, que
  aún no existe): el programa de vértices de las pruebas de pipelines pone
  todos los vértices en un punto (compararía dos imágenes vacías), y
  convertir DXIL a SPIR-V en el PC de Windows pide enlazar dxil-spirv en el
  build, que es ya la etapa 1 del plan. La primera prueba de equivalencia
  recomendada es de cómputo, byte a byte.
- Un ejecutable nativo de Linux: sería reescribir la parte de Wine que el
  título usa.
- Usar la interfaz de interoperación de vkd3d-proton: solo existe bajo
  Proton y ataría la capa a sus detalles internos.
- Elegir asignador de memoria para Vulkan, o abstraer `larp-gpu` con un
  `trait`: antes de tener el segundo backend sería código para un caso
  hipotético.

Sin comprobar: todo rendimiento (no hay ningún número de Vulkan propio);
cuánto de la CPU del frame es de vkd3d-proton; los escaladores por su API
de Vulkan (en particular FSR 4 bajo Proton); que dxil-spirv se compile con
MSVC dentro del build.

GitHub: desde `a9bb2a0` (6 dic, 23:32 UTC) no hay ninguna ejecución:
Actions está desactivado en el repositorio y **no se usa** (decisión del
usuario: compilar en cada PC por su sesión remota es más rápido). Lo que
compila y prueba el código de Windows son los dos PCs.

## Fase 11: el parón de 20 s que acabó en cierre, y el coste por draw de la capa

Encargo del usuario: «sí, hay que arreglar eso, luego seguir con la
optimización máxima». Dos partes, en ese orden. **No se tocó
`crates/larp-shader/src`: nadie retraduce por esta fase.** Nada de lo que
se graba, se envía o se presenta cambia.

### Parte A: el parón (PC de Linux, 7 dic, 01:55 UTC)

Build `22f7921`, RX 9060 XT, 2560x1440 con FSR, generación de frames de
FSR 2x encendida 23 minutos antes en el menú F10, 32 minutos de juego.
El log guardado es `~/.local/share/larp/play-crash-20261207-0155.log`
(con `crashes-`, `title-crashcontext-` y `title-minidump-` de la misma
hora).

**Lo que se sabe (leído del log y del código):**

- El último frame empezó hacia las 01:55:22,9. A las 01:55:53 un hilo del
  propio título escribió en la dirección 0 desde `+0x2215c35`: es el
  vigilante de 30 s del título (`docs/troubleshooting-and-crashes.md` lo
  lista con esa dirección; `crates/larp-loader/src/hooks.rs` describe el
  latido que mira una vez por segundo y que mata tras 30 miradas sin
  cambio). **El cierre es la consecuencia; el defecto son los 30 s sin
  frame.**
- Durante el parón ningún hilo de la capa anotó una espera, el hilo que
  envía estaba entre envíos, ninguna cola retenía nada, los cerrojos de
  guardas y diario estaban libres. Un hilo de almacenamiento (`dstorage
  2`) tomó el cerrojo de las guardas 5,7 s **después** de empezar el parón
  (seguía leyendo para el título) y luego nada en 14,3 s.
- El `crash.log` del título dice dónde estaba el juego: acababa de
  empezar una escena (`Current AnimScene` unos 3-5 s antes del último
  frame; `Current SRL Name: int_chase_INT_CHASE_EXT_RS1`, `SRL State:
  Prestream`; la cámara a 2,6 km del jugador; `Streaming Requests: 38`).
  Los draws por frame bajaron de 7.234 a 3.364 en los últimos 5 s y la
  memoria de la tarjeta subió de 12.290 a 12.796 MB en 45 s (presupuesto
  15.448: no se pasó).
- No hubo reinicio de la tarjeta, ni falta de memoria, ni volcado del
  sistema. Ninguna línea `WARN`/`ERROR` en los 8 minutos anteriores. Los
  cuatro tirones anteriores de la sesión fueron del arranque y del cambio
  de ajustes de las 01:32.
- La generación de frames llevaba 23 minutos encendida con 2 `Present` por
  frame de 0,0 a 1,2 ms; en el parón no hay ninguna línea suya.

**Lo que se sospecha, y por qué:** que el bucle del título se quedó
esperando a que terminara de cargarse la escena a la que saltaba la cámara
(el estado `Prestream`, las 38 peticiones pendientes, las lecturas de
almacenamiento que siguen 5,7 s y luego callan) y esa espera duró más de
30 s o no iba a terminar. Si lo que no llegó fue una lectura de
almacenamiento (el título sondea sus entradas de estado con `Sleep(1)` y
nunca espera dentro de una llamada nuestra: `dstorage.rs`, `is_complete`),
algo de la tarjeta, o un bloqueo entre hilos del título, **no se sabe**: el
log no tenía con qué decirlo. Las pilas de todos los hilos salían en el
segundo aviso de parón, a los 60 s, y el título se mata a los 30;
`LARP_STACKS_AT_KILL` estaba apagado.

**La generación de frames** no está implicada por ninguna línea, ni
descartada: el present del título comparte un cerrojo con el hilo que
reparte los frames generados (`dlssfg.rs`, `PRESENTING`) y esa espera no
tenía nota. Las sesiones anteriores del mismo día, sin generación, no
tuvieron parón; es una sola ocurrencia. Como paso de diagnóstico (no como
arreglo): si se repite, jugar una sesión con la generación apagada (F10)
y ver si vuelve.

**No se encontró la causa, así que no hay arreglo de la causa.** Lo que
cambió es que la siguiente vez el log lo diga:

| Cambio | Interruptor | Comprobado | Qué mirar |
|---|---|---|---|
| A los 5 s de parón y otra vez con el aviso de los 20 s, el log dice dónde está **cada hilo del proceso**: `stall: no frame begun for N s ...; where every thread is:` y una línea por hilo con su id, su nombre, si es el hilo de actualización, de render o el que presenta del título (los papeles de la fase 8), la espera o el sitio de la capa que anotó, y sus 20 marcos de pila más internos como `módulo+desplazamiento` (el del título sale como `larp-image-<hash>.dll+0x...`). También en `stalls.log`. Lo lee `larp_loader::threads_now` con lo que ya usaba `dump_stacks` (`crates/larp-loader/src/stacks.rs`) | `LARP_STALL_THREADS` (activo; `0`/`off` lo apaga; 8 veces por ejecución como mucho) | `a_parked_thread_is_named_with_its_frames` (`larp-loader`): un hilo aparcado en una espera conocida sale por su nombre, con marcos leídos, el más interno del sistema y alguno del ejecutable. Pruebas puras en `stall.rs`: el texto de la línea, el interruptor. Dónde corrieron: abajo | Las líneas, si vuelve a pasar |
| Notas en los sitios donde un hilo del título puede estar parado dentro de la capa sin ninguna: el sueño del limitador (`FrameWait`), el sueño del driver antes del tick (`ReflexSleep`), el `Present` del swap chain en cualquiera de los dos hilos (`SwapPresent`), el present del título esperando el cerrojo de la generación de frames (`PresentLock`) y dentro de ella (`Generation`), la llamada a la biblioteca del escalador (`UpscalerCall`), las dos esperas de una cola de almacenamiento (`StorageWait`). Los dos sueños no cuentan como causa de un tirón | ninguno: son las mismas escrituras en la línea de caché del propio hilo que ya hacían las demás notas; unas pocas por frame | `stall.rs`: cada nota se lee por su número; una nota dentro de otra devuelve la de fuera; un sueño del limitador no es causa de tirón | Las líneas `hitch:` nombran ahora estas esperas |
| En esos mismos avisos, el estado de las colas de almacenamiento, sin esperar por su cerrojo: `storage: N queues; commands not submitted, reads waiting for a worker, reads running, status entries not written, failures not reported; staging in use` | con `LARP_STALL_THREADS` | compila; sin prueba de ejecución (su texto no tiene lógica que probar) | Si en un parón quedan lecturas en marcha o entradas de estado sin escribir |
| `LARP_STACKS_AT_KILL` pasa a estar encendido: al matar el vigilante del título, las pilas completas de todos los hilos | `LARP_STACKS_AT_KILL=0` lo apaga | ya existía; cambia el valor por defecto | — |

Cómo se hizo seguro leer los hilos: cada hilo se suspende solo mientras el
sistema copia su contexto y su pila a memoria reservada antes
(`SuspendThread`, `GetThreadContext`, `ReadProcessMemory`, `ResumeThread`);
entre suspender y reanudar no se toma ningún cerrojo, no se reserva
memoria y no se escribe nada, así que un hilo detenido con el cerrojo del
montón, del cargador o del log no puede parar al vigilante. El recorrido
de la pila se hace después, sobre la copia. La línea propia del parón sale
**antes** de tocar ningún hilo.

Qué hacer si vuelve a pasar: no relanzar antes de guardar
`~/.local/share/larp/play.log` (se sobrescribe en el siguiente arranque),
`data/stalls.log` y `data/7952987A/crashes.log` (en Windows, los del
directorio de datos de `larp`). Con esas líneas se sabe en qué llamada
estaba cada hilo del título. `LARP_TITLE_WATCHDOG=0` (ya existía) le dice
al vigilante que no mate: sirve para ver si el parón termina solo, no
como arreglo.

Comprobado, y dónde (commit `2fe151f`, el juego cerrado en los dos PCs):

- PC de Windows (RTX 5070 Ti): `cargo build --release -p larp` bien, 72 s,
  sin avisos nuevos; `a_parked_thread_is_named_with_its_frames` pasa; las
  6 pruebas de `stall::tests` pasan; `cargo test --workspace
  --no-fail-fast` sin fallos (larp 41, larp_core 25, larp_formats 38,
  larp_game 61, larp_gpu 205, larp_hle 161, larp_loader 6, larp_shader 48).
- PC de Linux (RX 9060 XT): `./linux/build.sh` bien, 30 s, sin avisos
  nuevos; `./linux/run.sh --dry-run` código 0; y
  `a_parked_thread_is_named_with_its_frames` **pasa bajo Proton
  Experimental** (el exe de pruebas de `larp-loader` hecho con `cargo
  xwin test --no-run` y ejecutado con `umu-run` en un prefijo desechable):
  leer dónde está otro hilo (suspender, contexto, copia de pila,
  recorrido, `módulo+desplazamiento`) funciona bajo Wine, que es donde
  ocurrió el parón.
- Aquí: `tools/check-windows.sh` (el único aviso es el de siempre) y las
  pruebas de Linux.
- **Sin comprobar:** las líneas en un parón real (ninguna prueba para el
  título 5 s), y por tanto cuánto ocupan con los hilos reales del juego
  (unos 100 hilos, una línea cada uno).

No se hizo, y por qué:

- Alimentar al vigilante durante un parón así: el mecanismo existe
  (`pipeline/make.rs`, `feeder`) pero solo para esperas que la capa conoce
  (pipelines). Aquí no había ninguna espera de la capa: alimentarlo
  convertiría un cierre en un bloqueo sin fin.
- Auditar `dstorage.rs` en busca de una entrada de estado que no se
  escriba: sin indicio de cuál, es buscar a ciegas; la línea `storage:` lo
  dirá.
- Desensamblar `+0x2215c35` del título: no hay archivos del juego aquí.

### Parte B: el coste por draw de la capa en el hilo que envía

Medido en el PC de Linux (`perf record -g`, 30 s, 146.747 muestras, unos
7.000 draws por frame, 25-29 fps): `submissions: preparing` 12,7 ms de un
frame de 37,3 ms, dentro del `ExecuteCommandLists` del título (15,7 ms),
en el hilo que presenta (15,1 ms de procesador por frame). Escala con los
draws: 3 ms con 1.500, 6 con 4.400, 12-14 con 7.000-8.000.

**Qué es «preparing», por el código** (`host.rs`, `Host::submit`): el
tiempo desde que el envío tiene su número hasta que sus listas están
listas para el host, menos las esperas por envíos en vuelo. Dentro, por
orden: la pregunta única al diario de escrituras (un pase por todos los
pasos de todas las listas para reunir los tramos, `ask_once`); los pasos
de cada lista (`run_deferred`: copias, rellenos, refrescos y
declaraciones de escritura de shaders; upstream contó 14.000 pasos por
frame); el preludio de cada lista; el vaciado de los refrescos
(`Batch::flush`, repartido en hilos desde 4 copias); las instantáneas;
los envíos de texturas, de piezas y del heap; y el trabajo de la tarjeta
antes de las listas (`card_before`). Antes y después, fuera de
«preparing» pero dentro del `ExecuteCommandLists` del título: el plan de
orden en la tarjeta (`plan_card_order`, otro pase por todos los pasos,
con una copia contada de cada copia que nombran), la comprobación contra
los vuelos, el barrido, las vistas que esperaban (`make_waiting`), el
`ExecuteCommandLists` del host y lo de después.

**Qué dice el perfil, y qué no.** 1 % de las muestras son unos 3,4 ms de
procesador por frame sumando todos los hilos (el proceso gastaba 343 ms
por frame). El hilo que presenta, con 15,1 ms, es el 4,4 % de las
muestras. El perfil que se guardó está cortado por módulo y por función,
**no por hilo ni por cadena de llamadas**, y el `perf.data` se borró tras
el informe. Lo que permite afirmar:

- El código propio de `host.rs` es el 0,48 % (1,6 ms por frame entre
  todos los hilos): de los 12,7 ms de «preparing», al menos 11 están en lo
  que `Host::submit` llama, no en sus bucles.
- `larp_gpu::draw` (4,06 %, 14 ms por frame: `State::stand`,
  `stage_lists`, `list_entry`, `bind`, `readable`) y `larp_gpu::descriptor`
  (3,10 %) son de los hilos que **graban** (9 hilos, 83,5 ms sumados, 17 en
  el más cargado, en un frame de 37): corren en paralelo y ninguno llena
  el frame. Abaratarlos no acorta el tramo en serie.
- Lo que el hilo que envía gasta en el kernel (preguntas al diario), en
  vkd3d-proton y RADV (preludios, copias, el `ExecuteCommandLists` del
  host), en `memcpy` y en `larp_read_in_place_at` no se puede separar de
  lo que gastan ahí los otros 26 hilos.

**Por eso no entra ninguna optimización en esta fase.** El encargo pedía
decir la ganancia esperada en ms antes de escribir código y no meter nada
que esperase menos de 1 ms de los 12,7; con un perfil que no separa el
hilo que envía, ninguna de las candidatas llega a esa cifra con evidencia
(la fase 6 ya enseñó lo que cuesta cambiar sin ella). Lo que entra es la
medida que faltaba, que sí se puede comprobar aquí:

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| Cuarta línea de `frame costs`: `submissions by stage, per frame ... (X ms in all): <etapa> N ms, ...`, cada 5 s y una vez por minuto la de la ejecución: el tiempo del hilo que envía en cada etapa de `Host::submit` (las 17 que ya marcaba `submitzones.rs` para el perfilador: el cerrojo, el plan, la comprobación contra los vuelos, el barrido, las vistas que esperaban, la pregunta al diario, los pasos de las listas, los preludios, el vaciado de refrescos, las instantáneas, los envíos de piezas, de texturas, pequeños y del heap, el trabajo de la tarjeta antes, el `ExecuteCommandLists` del host, lo de después, y la espera de un envío esperado), de mayor a menor, sin las de menos de 0,01 ms. «preparing» es la suma desde la pregunta al diario hasta el trabajo de la tarjeta antes, menos sus esperas por vuelos | `LARP_FRAME_COSTS` (el de la fase 8; `0` no lee ningún reloj ni dice la línea). Añade unas 17 lecturas de reloj por envío (unas 170 por frame con 10 envíos) y una suma atómica por etapa | Prueba unitaria en `framecosts.rs` (el texto, el orden, lo que se deja fuera, y que las etapas son las 17 primeras de `Place`). Dónde corrió: abajo | La línea, en una escena de más de 6.000 draws |

Comprobado, y dónde (commit `6e34d55`, el juego cerrado en los dos PCs):

- PC de Windows (RTX 5070 Ti): `cargo build --release -p larp` bien, 72 s,
  sin avisos nuevos; las 4 pruebas de `framecosts` pasan; `cargo test
  --workspace --no-fail-fast` sin fallos (larp_gpu 205, larp_hle 161,
  larp_loader 6); y las 8 pruebas del dispositivo de la capa de los cuatro
  pasos del workflow, en la tarjeta real y sin `LARP_WARP`, pasan (hacen
  envíos por `Host::submit` con las etapas cronometradas).
- PC de Linux (RX 9060 XT): `./linux/build.sh` bien, 30 s, sin avisos
  nuevos; `./linux/run.sh --dry-run` código 0.
- Aquí: `tools/check-windows.sh` y las pruebas de Linux.
- **Sin comprobar:** la línea con un frame real del juego, y que sus 170
  lecturas de reloj por frame no muevan `times between presents`
  (`LARP_FRAME_COSTS=0` las quita).

Candidatas, para cuando la línea y un perfil por cadena de llamadas digan
dónde están los 12,7 ms (ninguna está hecha):

- Si mandan «the lists' steps» o «the write-watch asking»: los pases
  repetidos por todos los pasos de un envío (`ask_once`, `plan_card_order`
  con su `Arc::clone` por paso, `late_blocked`, `run_deferred` con una
  búsqueda en `PLANNED` por paso, `Touch::of`); un índice por lista hecho
  al grabar los evitaría, y eso sí es estado por lista que los hilos que
  graban pueden dejar hecho.
- Si manda «preludes» o «the card's work before the lists»: es tiempo del
  host (vkd3d-proton y RADV grabando listas nuestras); lo decide el camino
  Vulkan (`docs/vulkan.md`), no esta capa.
- Si manda «the host's ExecuteCommandLists and signals»: igual.
- Si manda «the refreshes' flush»: son las copias de memoria del título
  (fase 2), ya repartidas en hilos.

`zlib_rs::inflate` (3,4 %) y el audio (`opus`, `xma`, 2,2 %) corren en los
hilos de almacenamiento y de audio, no en el tramo en serie; no se vio
nada que sobre: se dejan.

Qué mandar de la siguiente sesión (escena de más de 6.000 draws, un par
de minutos):

- tres o cuatro grupos de las **cuatro** líneas `frame costs per frame
  since the last such line` con su línea `host: N fps`, y las últimas
  `over the run`;
- un `perf record -F 499 -g` de 30 s del proceso en esa escena, **sin
  borrar el `perf.data`** hasta sacar: las muestras por hilo, y de las
  muestras cuya cadena pasa por `Host::submit`, el tiempo propio por
  (módulo, función) y el inclusivo por la función que `Host::submit` llama
  directamente;
- si hubo un parón: lo de la parte A.

No se hizo, y por qué:

- Ninguna optimización de `draw.rs` (`stand`, `stage_lists`,
  `list_entry`, `bind`): es trabajo de los hilos que graban, en paralelo;
  la ganancia esperada en el tramo en serie es 0.
- Mover trabajo del envío a los hilos que graban, o repartir los pasos de
  las listas en hilos al enviar: los pasos de una lista se ejecutan en
  orden con los de las demás (un paso que escribe memoria del título
  vacía los refrescos pendientes de todas), así que no es estado por
  lista; sin saber qué etapa manda no hay con qué justificar el riesgo.
- Cortar el perfil existente por hilo: el `perf.data` ya no existe.

## Fase 12: el heap gráfico alimentado, sin la cola de copia

Encargo: reducir el tiempo que la tarjeta pasa sin ejecutar listas dentro
de un frame y lo que cuestan en procesador los envíos. **No se tocó
`crates/larp-shader/src`: nadie retraduce por esta fase.** Los bytes que
llegan a la tarjeta son los mismos; cambia por dónde llegan.

### La medición de partida

PC de Linux (RX 9060 XT, RADV de Mesa 26.3.1, vkd3d-proton, perfil Series
S, FSR), sesión del 7 dic 03:43-04:44 UTC con `LARP_CARD_TIMES=1`, build
`652cb91`. Por frame:

| Momento | 03:48 | 04:15 | 04:00 | 04:44 |
|---|---|---|---|---|
| draws, fps | 1.312, 49,9 | 3.788, 32,2 | 8.618, 27,2 | 7.504, 27,7 |
| `submissions by stage`: total | 3,8 ms | 6,9 | 10,1 | 11,7 |
| de eso `small and heap sends` | 0,94 ms | 3,18 | 5,70 | 6,39 |
| cola gráfica (`the card's time by what ran`) | 16,87 ms | 18,03 | 28,57 | — |
| `between lists` | 3,50 ms | 8,54 | 9,89 | — |
| `... sent and not begun, behind a wait for the copy queue` | 1,17 ms | 2,65 | 2,33 | — |
| `... a submission not yet sent` | 0,27 ms | 3,47 | 4,61 | — |

Y de las 04:44 (7.500-8.400 draws):

- `the copy queue per frame: copies sent (MB) of the fed graphics heap
  6930.5 (30.62), of buffer objects 81.5 (18.06), of taken buffers 9.0
  (4.56), of pieces 118.9 (2.16); 8.0 lists, 8.0 fence signals; host
  submissions put behind it 8.0, of them 8.0 it had not reached`: todos
  los envíos esperan a la cola de copia, y de sus 7.140 copias por frame
  6.930 son del heap.
- `the fed graphics heap's copies by where they lie`: 7,9 envíos de 8.304
  copias; 1.329 empiezan antes del final de la anterior, 175 justo en él
  (69 con sus trozos de subida también contiguos), 1.561 a menos de 64
  bytes, 5.098 a menos de 4.096 (1.176 KB de huecos), 132 más lejos: 140
  bloques si se fusionaran con sus huecos.
- `the time submissions stood sent and not begun` (04:32): tras la espera
  por la cola de copia, 3,97 ms en 9,4 tramos; **2,77 ms de ellos en 1,8
  tramos** de envíos que llegaron con la cola gráfica ya vacía (los otros
  7,6 se habían enviado 7 ms antes de que acabara la lista anterior y
  esperan 0,16 ms cada uno, lo mismo que los envíos sin espera). Es
  decir: la espera cuesta cuando la tarjeta ya está parada esperando a la
  CPU, y cuesta lo que tarda la cola de copia en ejecutar lo suyo.
- `compute queue 0.00 ms in 0 kinds`: en esta sesión todo va por la cola
  gráfica del host.
- `card memory the CPU maps supported=true way="GPU_UPLOAD"`.

### Qué se leyó

- `crates/larp-gpu/src/heapfeed.rs`: el heap gráfico del título es un solo
  buffer en la memoria de la tarjeta. Cada anuncio del título (`written`,
  línea 587) toma los bytes de la memoria del título a memoria de subida
  bajo el cerrojo de la alimentación (`Feed::queue`, 402) y encola una
  copia; antes de cada envío (`take_for_send`, 1729) las copias van a la
  cola de copia. Los tramos que solo escribe la tarjeta (`cards_own`, los
  heaps de frame 4 y 5) se rechazan; lo que los shaders escriben en el
  heap vive solo en el buffer de la tarjeta (`Shadow::writes_stay`,
  `shadow.rs`).
- `crates/larp-gpu/src/host.rs`: `small_and_heap_send` (6904) junta las
  copias de piezas, objetos y heap; `copy_send_refs` (7177) las ordena
  (`copy_runs_core`, 300: descarta las cubiertas por otras posteriores y
  separa en tandas las que se pisan), une las exactamente contiguas en
  destino **y** en origen, graba un `CopyBufferRegion` por copia y ejecuta
  la lista en la cola de copia; `behind_copies` (7319) señala su valla y
  pone un `Wait` en la cola del envío. La etapa `small and heap sends` de
  `frame costs` es el tramo `Place::SmallSend` de `Host::submit` (9973):
  todo lo anterior, llamadas al host incluidas.
- `crates/larp-gpu/src/queues.rs:8-13`: por qué la cola de copia no se
  ordena contra el trabajo anterior de ninguna cola: son copias de bytes
  «that a title event says are final and that no list still to run
  depends on as they were (the fed graphics heap, buffer objects, taken
  buffers, the pieces' bytes)». Y `host.rs:6887`: «On the console a CPU
  write there is seen by all GPU work that has not run».
- `crates/larp-gpu/src/cardzones.rs:45-55`: las listas de la cola de copia
  no llevan timestamps; lo que cuestan a las colas del host es el tiempo
  que los envíos pasan detrás de su espera.
- vkd3d-proton (`/home/user/third_party/vkd3d-proton`, `16ff748`):
  `libs/vkd3d/device.c:3138-3142`, la cola de copia va a una familia de
  solo transferencia si el driver la expone y si no a la de cómputo;
  `command.c:24666-24720` (`d3d12_command_queue_needs_cpu_waits`: «RADV
  where transfer queue are not exposed and we're oversubscribed for
  COMPUTE + COPY») y `25033-25091`: el `Wait` de una cola gráfica sobre
  la valla de otra se resuelve como una espera de semáforo en su
  siguiente `vkQueueSubmit`. `device.c:9678`: `GPUUploadHeapSupported`
  sale de `memory_info.has_gpu_upload_heap`. No se leyó el código de RADV
  (no está aquí): cómo ejecuta cada `vkCmdCopyBuffer` queda sin
  comprobar.
- `git log -- crates/larp-gpu/src/heapfeed.rs`: en este repositorio la
  historia de upstream llega aplastada (dos commits); las razones están en
  los comentarios de los módulos, que son los citados.

### Qué se cambió

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| **Alimentación directa.** El buffer del heap se coloca en un heap `D3D12_HEAP_TYPE_GPU_UPLOAD` (memoria de la tarjeta que la CPU mapea; `Host::mapped_uav_buffer_in_heap`, `host.rs:15082`) y queda mapeado. Cada anuncio escribe sus bytes de la memoria del título **directamente en el buffer**, en su desplazamiento, bajo el mismo cerrojo y en el mismo orden que antes (`heapfeed.rs`, `put`, 311; `Feed::queue`, 402), seguido de un `sfence`. Del heap ya no hay memoria de subida, ni copias, ni lista en la cola de copia. Antes de enviar las listas, el envío toma y suelta el cerrojo (`landed`, 302): un anuncio a medias en otro hilo termina de escribir antes, como antes el envío esperaba en ese cerrojo. Si el host no tiene esos heaps, o el heap o el mapeo fallan, se alimenta por la cola de copia como antes, sin tocar nada. Las demás clases de la cola de copia (objetos, buffers tomados, piezas) no cambian | `LARP_HEAP_FEED_DIRECT` (activo; `0`/`off` deja el camino anterior) | `tools/check-windows.sh` sin avisos nuevos; pruebas de abajo | Todo lo de «Qué comparar» |
| Línea nueva con `LARP_CARD_TIMES`: `the fed graphics heap's announcements (LARP_CARD_TIMES), per frame: N ranges, X MB, the feed's lock held by them T microseconds; ...`, con los dos caminos (dice cuál) | con `LARP_CARD_TIMES` | compila | Es el coste que la alimentación directa puede subir: ver abajo |
| La línea de arranque dice el camino: `the title's graphics heap ...: one buffer in the card's memory that the CPU maps, written from title memory at the title's announcements (LARP_HEAP_FEED_DIRECT; no copy queued or sent for it)`; y `perf: fed graphics heap written straight into a card buffer the CPU maps (LARP_HEAP_FEED_DIRECT) on=true` | — | — | — |

**Por qué es el mismo resultado.** Los bytes son los mismos y se toman en
el mismo momento (el anuncio). Lo que cambia es cuándo están en la
tarjeta: antes, cuando la cola de copia ejecutaba la copia enviada con el
envío siguiente; ahora, al volver el anuncio. Las listas ya enviadas que
aún no han corrido los ven antes. Eso ya podía pasar: la cola de copia no
se ordena detrás del trabajo anterior de la cola gráfica, precisamente
porque upstream afirma que ninguna lista por correr depende de esos bytes
como eran (`queues.rs:8-13`), y es el orden de la consola, donde el heap
es memoria compartida. Lo que la tarjeta escribe (los tramos `cards_own`
y cualquier escritura de shaders) no se toca: solo se escriben los tramos
anunciados, igual que antes.

**Por qué activo por defecto.** La regla del fork pide una prueba que
ejerza el camino nuevo y dé lo mismo que el viejo. Hay dos:

- `heapfeed::tests::the_direct_feed_leaves_the_card_buffer_as_the_queued_copies_do`
  (sin tarjeta): 4.000 anuncios al azar sobre una memoria «del título»
  que se va escribiendo entre ellos, con tramos propios de la tarjeta; en
  cada envío el buffer alimentado directo es byte a byte el que dejan las
  copias encoladas, y los tramos de la tarjeta quedan intactos.
- `host::mapped_heap_tests::bytes_written_into_the_mapped_card_heap_are_the_ones_the_card_reads`
  (`--ignored`, en el dispositivo de la capa): lo escrito por el mapeo es
  lo que la tarjeta copia fuera, por el propio buffer y por otro colocado
  en otra línea del mismo heap (los que hace `Shadow::on_element` para las
  vistas tipadas), y lo sobrescrito después es lo que lee una lista
  posterior.

Lo que ninguna prueba puede decir sin el juego es que el título no tenga
una lista pendiente que dependa de bytes viejos durante los pocos
milisegundos que ahora se adelantan: es la misma condición de la que ya
dependía la cola de copia, pero la ventana es mayor. **Si aparece
geometría o iluminación corrupta que antes no estaba, `LARP_HEAP_FEED_DIRECT=0`
vuelve al camino anterior** y hay que decirlo.

### Qué se buscó antes de escribirlo

- Buffers con acceso no ordenado en heaps `GPU_UPLOAD` ya existen en el
  repo: las ventanas mapeadas (`shadow.rs:408`, `window_mapped_for`) y el
  directorio de páginas (`memory.rs:241`); `Host::card_mapped_buffer_as`
  los hace «committed». Lo nuevo es uno colocado en un heap propio, que el
  heap alimentado necesita por sus buffers en otras líneas.
- `LARP_OPT_COPY_BATCH` (upstream) ya une copias contiguas en destino y
  origen: de 8.304 copias solo 69 lo son.
- `LARP_RADV_TRANSFER_QUEUE=1` (upstream, opcional, `linux/run.sh:252`;
  `docs/troubleshooting-and-crashes.md` lo da como «~2x» en una RX 7900
  XTX): pone `RADV_EXPERIMENTAL=transfer_queue` para que la cola de copia
  tenga cola propia en vez de compartir la de cómputo. No está puesto en
  el PC del usuario. Es un interruptor experimental del driver; no se
  activa por defecto. Es el A/B más barato que queda (abajo).

### Comprobado, y dónde

Commit `6b84b8b`.

- Aquí: `tools/check-windows.sh` (los avisos de siempre, ninguno nuevo;
  `clippy -p larp-gpu` no nombra nada de lo añadido) y `cargo test -p
  larp-shader -p larp-formats -p larp-core`.
- PC de Linux (RX 9060 XT, RADV, **con el juego en marcha** en la misma
  tarjeta y sin tocarlo): el exe de pruebas de `larp-gpu` hecho con `cargo
  xwin test -p larp-gpu --lib --no-run` (54 s) y ejecutado con `umu-run`
  y Proton Experimental en un prefijo desechable:
  - `heapfeed::tests::the_direct_feed_leaves_the_card_buffer_as_the_queued_copies_do ... ok`;
  - `host::mapped_heap_tests::bytes_written_into_the_mapped_card_heap_are_the_ones_the_card_reads ... ok`
    (0,44 s; ninguna línea `no heaps in the card's memory`): en
    vkd3d-proton sobre esa tarjeta, un heap `GPU_UPLOAD` con un buffer de
    acceso no ordenado colocado y mapeado funciona, y la tarjeta lee lo
    que la CPU escribe, también por un segundo buffer colocado en el
    mismo heap.
  - El build de release compila (82 s, a una carpeta aparte, sin avisos
    nuevos). **`./linux/build.sh` y `./linux/run.sh --dry-run` no se
    ejecutaron**: el juego seguía abierto con el exe anterior (`6e34d55`)
    y la sesión del PC no compila encima ni pisa su `play.log`. Quedan
    para cuando el usuario cierre el juego.
- **No hay medición posterior**: ninguna sesión de juego ha arrancado con
  este build. Los números de «después» no existen todavía.
- Windows: sin ejecutar nada (esta fase no tuvo la sesión de ese PC).

### Qué comparar en la siguiente sesión (con `LARP_CARD_TIMES=1`, que ya está puesto)

En una escena de 7.000-8.500 draws, contra los números de arriba:

1. Arranque: `the title's graphics heap ...` debe decir `that the CPU
   maps, written from title memory`. Si dice `through the copy queue`, el
   heap mapeado no se pudo hacer (habrá un `WARN host buffers: no heap in
   the card's memory that the CPU maps`).
2. `the copy queue per frame`: `of the fed graphics heap` debe ser 0.0
   (0.00) (antes 6.930 copias, 30,6 MB). Mirar cuántas `lists` y `host
   submissions put behind it` quedan (antes 8,0 y 8,0): son las de
   objetos, buffers tomados y piezas.
3. `submissions by stage`: `small and heap sends` (antes 6,4-6,7 ms a
   7.500-8.400 draws; 3,2 a 3.800). Se espera por debajo de 1 ms: quedan
   unas 210 copias de 7.140.
4. `the card's time by what ran`: `between lists: a submission sent and
   not begun, behind a wait for the copy queue` (antes 2,3-4,0 ms) y
   `between lists: a submission not yet sent` (antes 3,5-4,6 ms). La
   primera debe bajar (la cola de copia ejecuta 25 MB en vez de 55 y 200
   órdenes en vez de 7.000); cuánto, no se sabe.
5. `the fed graphics heap's announcements`: `the feed's lock held by them
   N microseconds`. **Es lo que puede empeorar**: los anuncios escriben
   ahora unos 30 MB por frame en memoria de la tarjeta a través del bus
   en vez de en memoria del PC. No hay valor anterior en el log (la línea
   es nueva): para tenerlo, una sesión con `LARP_HEAP_FEED_DIRECT=0` en la
   misma escena.
6. `host: N fps` y `the title's ExecuteCommandLists` de `frame costs`
   (antes 11,2-11,3 ms a 8.000 draws).
7. La imagen: geometría, pieles, sombras y luces como antes.

### No se hizo, y por qué

- **Fusionar copias vecinas con sus huecos** (8.304 → 140 bloques): los
  bytes del hueco tendrían que salir de la memoria del título, y lo que
  los shaders escriben en el heap solo está en el buffer de la tarjeta;
  nada en el código dice que esas escrituras caigan solo en `cards_own`.
  Copiar un hueco podría pisar una escritura de la tarjeta. Con la
  alimentación directa deja de hacer falta.
- **Las copias en la propia cola gráfica como preludio** (quitar la espera
  entre colas): no reduce las 7.000 órdenes por frame, mete su tiempo en
  la cola gráfica y cambia el orden frente a las listas anteriores. La
  alimentación directa quita la copia entera.
- **Objetos, buffers tomados y piezas directos también** (82 + 9 + 119
  copias, 25 MB por frame, que siguen haciendo esperar a los envíos): cada
  uno es un buffer propio con su ciclo de vida (`shadow.rs`,
  `uploaded_copy`, `owned_sends`; los objetos salen de la clase cuando un
  shader los escribe). Es el siguiente paso si la línea 4 de arriba sigue
  alta.
- **`LARP_RADV_TRANSFER_QUEUE=1` por defecto**: experimental en Mesa.
- **Enviar antes los envíos**: `a submission not yet sent` es la tarjeta
  esperando a la CPU; lo que la acorta es que el hilo que envía tarde
  menos, que es lo que hace este cambio.
- **«texture sends»** (2,3-2,8 ms por frame, la segunda etapa): es
  `texevents`, fuera del encargo.

Sin comprobar:

- Todo con el título: ni la imagen ni los tiempos.
- Windows (RTX 5070 Ti): `CreateHeap` con `GPU_UPLOAD` y buffers
  colocados con acceso no ordenado en el driver de NVIDIA; la prueba del
  dispositivo es la que lo dice
  (`cargo test -p larp-gpu --lib -- --ignored --test-threads=1 bytes_written_into_the_mapped_card_heap_are_the_ones_the_card_reads`).
  Si el heap no se puede hacer, la capa sigue por la cola de copia.
- Lo que tardan las escrituras por el bus (punto 5).

## Fase 13: lo que queda en la cola de copia, y de quién es el tiempo en que la tarjeta no tiene nada

Encargo: seguir quitando tiempo en que la tarjeta no ejecuta listas y
ordenar lo que queda por ganancia. **No se tocó `crates/larp-shader/src`:
nadie retraduce por esta fase.** Entran tres líneas nuevas de medida
(activas con `LARP_CARD_TIMES`) y un camino nuevo para dos clases de
copias que queda **apagado por defecto** porque sus pruebas no se han
podido ejecutar: sin poner nada, lo que se graba, se envía y se presenta
es lo mismo que en la fase 12.

### La medición de partida (la de después de la fase 12)

PC de Linux (RX 9060 XT, RADV, vkd3d-proton, Series S, FSR en `quality`:
1712x960 internos, antes `balanced`; por eso los fps no se comparan con
los de la fase 12, los milisegundos de procesador sí). Sesión del 7 dic
05:12-05:17 UTC, build `6b84b8b`, `LARP_CARD_TIMES=1`,
`LARP_HEAP_FEED_DIRECT` activo. Log guardado en ese PC:
`~/.local/share/larp/play-cardtimes-20261207.log`. Por frame:

| Momento | 05:14:54 | 05:17:37 |
|---|---|---|
| draws, fps (`host:`) | 2.924, 40,2 | 7.144, 30,1 |
| tiempo entre presents (`frame costs`) | 24,5 ms | 31,7 ms |
| `graphics queue` (suma de los tramos con trabajo) | 18,91 ms | 24,84 ms |
| `between lists` (no entra en esa suma) | 5,59 ms | 6,77 ms |
| `... a submission not yet sent` | 2,70 ms en 1,7 tramos | 3,53 ms en 1,6 (el mayor 10,2) |
| `... sent and not begun` | 2,20 ms en 14,2 | 2,45 ms en 15,3 |
| de eso `behind a wait for the copy queue` | 1,58 ms en 6,9 | 1,40 ms en 6,7 |
| de eso `no wait put on the queue` | 0,62 ms en 7,3 | 1,05 ms en 8,6 |
| `... lists of one submission` | 0,69 ms | 0,79 ms |
| `submissions by stage`: total | 4,5 ms | 6,4 ms |
| de eso `texture sends` | 1,50 ms | 3,15 ms |
| `the title's ExecuteCommandLists` | 5,3 ms | 7,1 ms |
| `the card had work of ours queued` | 22,0 ms (90 %) | 28,3 ms (89 %) |
| cola de copia: objetos / tomados / piezas | — | 69,9 copias (16,37 MB) / 8,0 (4,37) / 52,9 (1,48); 6,5 listas; 6,5 envíos detrás, los 6,5 sin alcanzar |
| anuncios del heap: cerrojo | — | 8.764 tramos, 28,9 MB, 4.873 µs sumados |

Dos lecturas de esa tabla que cambian lo que se creía:

- **La suma de la cola no incluye los huecos.** `cardzones.rs`, `report`
  (907): `queues[queue]` suma solo los tramos entre marcas; los huecos
  (`between`, 849) se añaden a la lista de los cuarenta más pesados, no a
  la suma. 24,84 + 6,77 = 31,6 ms, que es el frame (31,7); 18,91 + 5,59 =
  24,5, que es el frame (24,5). **El trabajo de la tarjeta por frame son
  24,8 ms a 7.100 draws y 18,9 ms a 2.900, no unos 17**, y el frame es
  exactamente trabajo más huecos: la tarjeta es la línea de tiempo del
  frame.
- **Los «after ...» no son huecos aparte.** `between lists: a list the
  queue had and not begun, after layer: copies back behind the lists`
  (1,05 / 0,66 ms) sale de `gaps.after` (`cardzones.rs:883`): es el mismo
  tiempo de `lists of one submission` y `sent and not begun`, repartido
  por el último trabajo que hubo antes del hueco. «copies back behind the
  lists» es la última lista de un envío, así que lo que hay detrás de ella
  es la espera por el envío siguiente. No hay nada que quitar ahí que no
  esté ya en las otras filas. Tampoco `the lists' read-backs of their
  timestamps` (0,51-0,56 ms): es lo que cuesta medir con
  `LARP_CARD_TIMES`, dentro de `lists of one submission`; sin la variable
  no está.

### Punto 1: la espera por la cola de copia

**Qué se leyó.**

- `host.rs`, `small_and_heap_send` (6931): junta las copias de piezas, de
  objetos y buffers tomados (`shadow::owned_sends`) y del heap y las manda
  por `copy_send_refs` (7204) a la cola de copia; los objetos de lectura
  de vuelta («readback») se separan y van por la cola gráfica, ordenados.
  `behind_copies` (7346), llamada desde `Host::submit` antes de las listas
  (10073): si se mandó algo a la cola de copia desde la última señal,
  señala su valla y pone un `Wait` en la cola del envío. **No sabe qué
  leen las listas**: el comentario de la llamada dice «the lists may read
  what any of them copies».
- Por qué un envío no puede saltarse la espera: lo que una lista lee por
  vistas elegidas de un heap no se sigue por vuelo (`queues.rs:38-41`,
  «a flight may read it through a view picked from a heap (not
  tracked)», y 52-54). No hay con qué decidir que un envío no lee una copia. No se
  hizo.
- `shadow.rs`: el objeto sube entero en cada cierre de un cerrojo de
  escritura (`object_written`, 3741), el buffer tomado igual
  (`taken_written`, 3764), y en el primer uso (`lookup`,
  `first_sends`, 3933); también al enviar una lista que lo usó con el
  cerrojo abierto (`host.rs`, antes de `SmallSend`). Los bytes se leen de
  la memoria del título a memoria de subida bajo `OWNED_SENDS`
  (`owned_upload_held`, 4009) y la copia se encola para el envío
  siguiente. La copia del objeto es un buffer «committed» de acceso no
  ordenado (`uploaded_copy`, 2247); la del tomado, uno de
  `owned_title_buffer` (`owned_copy`, 2034), salvo los del pool de alias,
  que van colocados en su heap (`poolheap.rs`).
- Qué garantiza hoy el orden: `queues.rs:8-13` y el comentario de
  `small_and_heap_send` («a buffer object no shader writes (it leaves the
  class otherwise), and a taken ring member is written by the CPU again
  only once the lists of its last use are behind the title's latency
  limit»). La cola de copia no se ordena detrás de ninguna lista
  anterior.
- Las piezas (`pieces.rs:38`, `sparse.rs:5`): trozos de un buffer
  **reservado** (`CreateReservedResource`), con su memoria mapeada por
  mosaicos. Un recurso reservado no se puede mapear en la CPU; **las
  piezas se quedan en la cola de copia.**
- vkd3d-proton `16ff748`, `libs/vkd3d/memory.c:2206-2216`
  (`vkd3d_memory_info_allow_suballocate`) y `vkd3d_private.h:333,804`: un
  buffer «committed» de menos de 2 MiB se corta de un bloque de 16 MiB sea
  cual sea su tipo de heap. Miles de copias pequeñas en `GPU_UPLOAD` no
  son un mapeo cada una bajo Proton. En Windows cada buffer mapeado es un
  mapeo propio; no se midió cuántos objetos viven a la vez (el contador
  `UPLOADED_LIVE` solo se dice en builds de diagnóstico).

**Qué se cambió.**

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| **Subidas directas.** La copia de un objeto de buffer y la de un buffer tomado que no es de lectura de vuelta ni del pool de alias se hacen en un heap `D3D12_HEAP_TYPE_GPU_UPLOAD` y quedan mapeadas (`Host::mapped_uav_buffer`, `host.rs:15185`; no usa los heaps de NVAPI, que son uno por buffer). Cada subida lee la memoria del título **directamente en el buffer de la copia**, bajo el mismo cerrojo y en el mismo orden que antes, seguida de un `sfence` (`shadow.rs`, `owned_upload`, 3960; `owned_upload_held`, 4009). De esas dos clases ya no hay memoria de subida, ni copia, ni nada en la cola de copia. Antes de enviar las listas, el envío toma y suelta el cerrojo (`uploads_landed`, 4174; `host.rs:10020`): una subida a medias en otro hilo termina antes. Si el host no tiene esos heaps, o uno no se puede hacer o mapear (un `WARN host buffers: no unordered-access buffer in the card's memory that the CPU maps`, una vez, y no se vuelve a intentar), la copia se hace como antes y va por la cola de copia | `LARP_UPLOADS_DIRECT` (**apagado por defecto**; `1`: objetos y tomados; `objects`: solo objetos; `0`/`off` o sin poner: como antes) | abajo: **nada ejecutado** | «Qué comparar» |
| Línea con `LARP_CARD_TIMES`: `buffer objects' and taken buffers' uploads (LARP_CARD_TIMES), per frame: written straight into their card buffers ... N of buffer objects (X MB), M of taken buffers (Y MB); the uploads' lock held by all of them, those queued for the copy queue too, T microseconds` | con `LARP_CARD_TIMES` | compila | Es el coste que puede subir (escribir por el bus); con `LARP_UPLOADS_DIRECT=0` la misma línea da el valor anterior |

**Por qué es el mismo resultado.** Los bytes son los mismos y se toman en
el mismo suceso. Con el interruptor puesto cambia cuándo están en la tarjeta: antes, cuando la cola
de copia ejecutaba la copia mandada con el envío siguiente; ahora, al
volver el suceso. Las listas ya enviadas que aún no han corrido los ven
antes; eso ya podía pasar (la cola de copia no se ordena detrás de la
gráfica) y es el orden de la consola. Es el mismo argumento de la fase
12, con la misma salvedad: **ninguna prueba sin el juego puede decir que
el título no tenga una lista pendiente que dependa de los bytes viejos
durante los milisegundos que ahora se adelantan.** Si con `=1` aparece
geometría, agua o iluminación corrupta que antes no estaba:
`LARP_UPLOADS_DIRECT=objects` (deja fuera los buffers tomados, que son los
que también escriben los shaders) y luego quitarla, y decir con cuál
desaparece.

**Por qué apagado por defecto.** La regla del fork pide, para activar
algo por defecto, una prueba ejecutada que ejerza el camino nuevo y dé lo
mismo que el viejo. Las pruebas están escritas (abajo) pero **no se ha
ejecutado ninguna**: la sesión del PC de Linux dejó de responder antes de
compilar, y la de Windows no se pudo usar desde esta fase. El camino del
heap (fase 12) sí se probó en el dispositivo antes de activarse; este no.
Pasar a activo es cambiar `DIRECT_UNSET` en `shadow.rs` cuando las tres
pruebas pasen en un dispositivo real y una sesión de juego con
`LARP_UPLOADS_DIRECT="1"` en `linux.env` no muestre nada raro.

**Ganancia esperada, sin inflar.** De los 1,40 ms de `behind a wait for
the copy queue`, 0,90 están en 1,6 envíos que llegaron con la cola vacía
(0,56 ms cada uno) y 0,50 en 5,6 enviados antes (0,09 cada uno). Los
envíos **sin** espera cuestan casi lo mismo: 0,40 ms cada uno de los que
llegan con la cola vacía y 0,095 cada uno de los demás (línea `the time
submissions stood sent and not begun`). Lo atribuible a la espera es
entonces del orden de 0,3 ms por frame, 0,9 como mucho, más lo que baje
`small and heap sends` (0,52 ms: quedan 53 copias de 131). Y la espera no
desaparece: las piezas siguen. Es una ganancia pequeña; se escribió
porque es comprobable y quita 20,7 de los 22,2 MB por frame de la cola de
copia.

### Punto 2: «a submission not yet sent»

**Qué se leyó.** `Host::submit` (`host.rs:9650`) hace todo bajo el cerrojo
de envíos, en el hilo del título que llama: plan, comprobación contra
vuelos, barrido, vistas que esperaban (`make_waiting`) y subidas a objetos
de textura (`object_send`, 7748), pregunta al diario, pasos y preludios de
cada lista, vaciado, instantáneas, piezas, texturas (`texture_send`, 7423:
`mips_send` 7596, `texture_drain` 7473, las vistas «due» y las que acaban
su espera), subidas pequeñas, `card_before`, y al final el
`ExecuteCommandLists` de las listas. Los envíos propios de la capa
(texturas, copias de tarjeta) ya salen a la cola gráfica según se graban,
antes que las listas: eso ya adelanta lo que se puede sin cambiar el orden.
`texture_drain` crea en ese hilo las texturas del host que aún no existen
(`h.texture(Maker::Drain)`, 7499) y `mips_send` mira la memoria de la
tarjeta una vez por envío (`crate::mips::submission()`).

**Qué no se sabía, y por qué no entra ninguna optimización aquí.** La
tarjeta se queda sin nada 1,6 veces por frame, 2,2 ms cada vez de media y
hasta 10. El log no decía si en ese rato el hilo que envía estaba dentro
de `Host::submit` (tiempo de la capa: se puede acortar) o aún no había
pedido el envío (tiempo del título grabando, o de la capa fuera de un
envío). Ningún hilo del proceso llega al tiempo del frame en procesador
(el más cargado, 14,4 ms de 31,7; «presenting» 7,3), así que no hay un
hilo saturado que señalar. Reordenar `texture_send` o sacarlo del camino
crítico toca estados de texturas que dependen de lo enviado hasta ese
momento (`crate::barriers::bracket`, las retenciones de `texevents`): a
ciegas no. Entra la medida que lo decide:

| Cambio | Interruptor | Comprobado |
|---|---|---|
| Línea `the time the graphics queue had nothing to run before a submission was sent (LARP_CARD_TIMES), per frame over N frames, by where the thread that sent it was meanwhile (...): <etapa> X ms, ..., before its submission began Y ms`: el hueco `a submission not yet sent` repartido entre las etapas del envío que lo cerró (las 17 de `submissions by stage`) y el tiempo anterior a que ese envío empezara. Cada etapa se anota también con el reloj de la cola gráfica (`cardzones::stage`, 524, desde `submitzones::timed`), leído contra el nuestro una vez por envío; el envío lleva las etapas hasta el momento de mandarse (`Sending::prep`) y al aterrizar sus listas `unsent_by` (822) reparte el hueco | `LARP_CARD_TIMES` (y `LARP_FRAME_COSTS` distinto de `0`, que es quien cronometra las etapas). Un `GetClockCalibration` más por envío | `cardzones::tests::an_empty_queues_time_goes_to_where_the_sender_was` |
| Línea `the submissions' texture sends by part (LARP_CARD_TIMES), per frame: the mip handles' look and copies X ms, the texture events' drain (...) Y ms, slots that were due Z ms, slots whose linger ended W ms` (`host.rs`, `texture_send_line`, 217) | `LARP_CARD_TIMES`. Cuatro lecturas de reloj por envío | compila |
| Línea `the card's time by class of work (LARP_CARD_TIMES), per frame ..., both queues: draws X ms, dispatches Y ms, the layer's own lists Z ms, lists' starts before a draw or dispatch W ms` (`cardzones.rs`, `class_of`, 1063) | `LARP_CARD_TIMES` | `cardzones::tests::marks_go_to_their_class` |

Cómo leer la primera en la siguiente sesión: si manda `before its
submission began`, la tarjeta espera al título (o a la capa grabando en
sus hilos: el coste por llamada de `list state and draws`), y acortar
`Host::submit` no la llena; si manda una etapa (lo esperable por tamaño es
`texture sends`), esa etapa es el siguiente objetivo y la segunda línea
dice cuál de sus cuatro partes.

### Punto 3: «copies back behind the lists» y el cerrojo de la alimentación

- «copies back behind the lists» como hueco no existe aparte (arriba). La
  lista en sí cuesta 0,24-0,25 ms de tarjeta por frame en 6-7 listas.
- El cerrojo de la alimentación directa: 4.873 µs sumados para 8.764
  tramos y 28,9 MB (0,56 µs por tramo; unos 5,9 GB/s con el cerrojo
  tomado: es el tiempo de tenerlo, no el de esperarlo). Lo
  pagan los hilos del título que anuncian, no el hilo que envía. No hay
  valor del camino anterior: la línea es de la fase 12. **No se tocó**:
  sin la sesión con `LARP_HEAP_FEED_DIRECT=0` en la misma escena no se
  sabe si escribir por el bus cuesta más o menos que escribir en memoria
  de subida, y nada indica contención (no se mide la espera). El `sfence`
  por tramo no se puede llevar al envío: solo vacía los búferes del
  procesador que lo ejecuta, y el que escribe es otro hilo.

### Punto 4: cómo medir `LARP_RADV_TRANSFER_QUEUE=1`

No se activa por defecto (`RADV_EXPERIMENTAL=transfer_queue` es un
interruptor experimental del driver; `linux/run.sh:252`). Qué hace, por
el código: vkd3d-proton pone la cola de copia en una familia de solo
transferencia si el driver la expone y si no en la de cómputo
(`libs/vkd3d/device.c:3138-3142`); la espera de la cola gráfica por su
valla es un semáforo en su siguiente `vkQueueSubmit`
(`command.c:25033-25091`). No se leyó RADV.

Con `LARP_UPLOADS_DIRECT=1` la cola de copia solo lleva las piezas (1,5 MB
por frame) y lo esperable es poco; sin ella lleva 22 MB. Para medirlo:

1. Misma escena (más de 6.500 draws), dos minutos, sin la variable; guardar
   `play.log`.
2. Añadir `LARP_RADV_TRANSFER_QUEUE="1"` a `~/.config/larp/linux.env`,
   arrancar, comprobar con el juego abierto que llegó
   (`tr '\0' '\n' < /proc/$(pgrep -f larp.exe | head -1)/environ | grep RADV_EXPERIMENTAL`),
   misma escena, dos minutos.
3. Comparar: `between lists: a submission sent and not begun, behind a
   wait for the copy queue` y su parte «before a submission sent under 1
   ms ...» en `the time submissions stood sent and not begun`; `host
   submissions put behind it N, of them M it had not reached` en `the copy
   queue per frame`; `host: N fps`; y `times between presents over the
   run` (p50, p99).
4. Si hay un cuelgue, imagen corrupta o un `WARN`/`ERROR` nuevo: quitar la
   línea. Para ver lo que hace con la cola de copia cargada como antes de
   la fase 12 (donde upstream midió su «~2x»), repetir los dos pasos con
   `LARP_HEAP_FEED_DIRECT="0"`.

### Punto 5: el reparto del trabajo de la tarjeta

De la línea `the card's time by what ran` de las 05:17:37 (7.144 draws,
frame de 31,7 ms). La línea solo nombra los cuarenta más pesados de 1.796
clases y los treinta programas de píxel más pesados de 879: **el reparto
entre draws y cómputo no se puede cerrar con ella**; la línea nueva `by
class of work` lo dará. Lo que sí dice:

| Parte | ms por frame | De dónde sale |
|---|---|---|
| Huecos (`between lists`) | 6,77 | no enviado 3,53; enviado y no empezado 2,45; entre listas de un envío 0,79 (0,56 de ello leer los timestamps: medida) |
| Listas propias de la capa, nombradas | 3,40 | FSR 0,99; estructuras de trazado de rayos 0,94; subidas a objetos de textura 0,62; texturas de profundidad y sus gemelas 0,40; copias de vuelta 0,25; copias de los mip 0,20 |
| Cómputo del título, los 17 programas nombrados | 5,64 | de 0,92 a 0,18 cada uno |
| Draws, los 30 programas de píxel más pesados de 879 | 3,83 | de 0,43 a 0,06 cada uno |
| Comienzos de lista | 0,17 | |
| **Sin nombrar en la línea** | 11,80 | los otros 849 programas de draws, el cómputo de menos de 0,17 ms y las listas de la capa más ligeras |
| Total de trabajo | 24,84 | `graphics queue` |

A 2.924 draws: trabajo 18,91 ms, huecos 5,59.

Qué se puede afirmar: quitando **todos** los huecos el frame de 7.100
draws bajaría de 31,7 a 24,8 ms (40 fps) y el de 2.900 de 24,5 a 18,9 (53
fps); eso es el techo de todo lo que queda de esta línea de trabajo, y los
huecos no se van a cero (15 envíos por frame a 0,1 ms cada uno son 1,5
ms que pone el host). A partir de ahí el límite es el trabajo: de los
24,8 ms, al menos 3,4 son listas de la capa (el escalador FSR 0,99 y las
estructuras de trazado de rayos 0,94; las subidas a objetos de textura,
0,62 ms en 2,6 listas por frame; las texturas de profundidad gemelas,
0,40) y el resto, unos
21 ms, es el render del título a 1712x960 en esa tarjeta por
vkd3d-proton y RADV. **Un tramo llega hasta la marca siguiente**, así que
los draws y el cómputo llevan dentro los clears, copias y barreras que el
título graba detrás.

### Comprobado, y dónde

Commits `47083f9` (subidas directas), `b1c94db` (el hueco por etapa y las
sumas por clase), `a45c13d` (las partes de `texture sends`).

- Aquí: `tools/check-windows.sh` (el aviso de siempre, ninguno nuevo;
  `clippy -p larp-gpu`: 57 avisos antes y después) y `cargo test -p
  larp-shader -p larp-formats -p larp-core`.
- **PC de Linux: nada.** La sesión de ese PC respondió a la lectura del
  log (05:23 UTC) y después su proceso terminó (`host_exit`, 05:27 UTC);
  la petición de compilar y pasar las pruebas quedó en cola sin
  respuesta. **Ninguna prueba de `larp-gpu` de esta fase se ha
  ejecutado**: `larp-gpu` solo se enlaza para Windows.
- Windows: sin ejecutar nada.

Lo que hay que ejecutar antes de poner `LARP_UPLOADS_DIRECT` (en cualquiera de los dos PCs; en
Linux con el exe de pruebas de `cargo xwin test -p larp-gpu --lib
--no-run` y `umu-run`, como en la fase 12):

- `shadow::uploads_direct_tests` (2): los valores del interruptor, y 3.000
  pasos de subidas de cinco copias sobre una memoria «del título» que se
  sigue escribiendo, directas contra encoladas, iguales en cada envío.
- `cardzones::tests` (2).
- `--ignored --test-threads=1 bytes_written_into_mapped_card_buffers_are_the_ones_the_card_reads`
  (dispositivo real): las dos clases de buffer en tres tamaños (64 KiB,
  320 KiB, 3 MiB) salen a cero, la tarjeta lee lo que la CPU escribió y lo
  que escribió encima, y una copia de la tarjeta dentro de uno queda entre
  los bytes de la CPU. Debe decir `mapped card buffers tested: 6 of 6`; si
  dice menos, ese host no hace esos buffers y la capa seguirá por la cola
  de copia para ellos.

### Qué comparar en la siguiente sesión (`LARP_CARD_TIMES=1` ya está puesto)

En una escena de 6.500-7.500 draws, contra la columna de las 05:17. Sin
tocar nada, la sesión siguiente ya da el punto 6, que es lo que decide la
fase siguiente. Los puntos 1 a 5 son para una sesión con
`LARP_UPLOADS_DIRECT="1"` en `~/.config/larp/linux.env`, **después** de
pasar las pruebas de arriba:

1. `perf: buffer objects' and taken buffers' bytes written straight into
   card buffers the CPU maps (LARP_UPLOADS_DIRECT): buffer objects and
   taken buffers` (sale en el primer uso de un objeto, no en el
   arranque), y ningún `WARN host buffers: no unordered-access buffer in
   the card's memory that the CPU maps`.
2. `the copy queue per frame`: `of buffer objects` y `of taken buffers`
   deben ser 0.0 (antes 69,9 y 8,0); `of pieces` como antes (52,9). Mirar
   `lists` y `host submissions put behind it` (antes 6,5 y 6,5): cuántos
   envíos siguen esperando por las piezas.
3. `buffer objects' and taken buffers' uploads`: unas 70 y 8 por frame,
   unos 16 y 4 MB, y los microsegundos del cerrojo. El valor anterior es
   el de la misma línea en la sesión sin la variable (dirá 0.0 subidas
   directas y el cerrojo de las encoladas).
4. `between lists: a submission sent and not begun, behind a wait for the
   copy queue` (antes 1,40 ms) y la línea `the time submissions stood sent
   and not begun`. Se espera una bajada de 0,3-0,9 ms.
5. `submissions by stage`: `small and heap sends` (antes 0,52 ms).
6. Las tres líneas nuevas: `the time the graphics queue had nothing to run
   before a submission was sent`, `the submissions' texture sends by
   part`, `the card's time by class of work`. **Son lo que decide la fase
   siguiente**: mandarlas enteras.
7. `host: N fps` y la imagen: geometría, agua, pieles, sombras, luces.

### No se hizo, y por qué

- **Que los envíos que no leen esas copias no esperen**: no se sabe qué
  lee un envío (`queues.rs:38-41`).
- **Las piezas directas**: son trozos de buffers reservados, que no se
  mapean (`sparse.rs:5`). Un segundo buffer colocado sobre el mismo heap
  para mapearlo sería memoria solapada entre un recurso reservado y uno
  colocado, que nada en el repo hace ni prueba.
- **Los objetos de lectura de vuelta directos**: van por la cola gráfica
  detrás de los vuelos de cómputo a propósito (`small_and_heap_send`: «no
  rule of the title's read so far orders a CPU write into it against
  that»).
- **Las copias que quedan, como preludio en la cola gráfica** (quitaría la
  espera entre colas): mete su tiempo en la cola gráfica y la espera vale
  unos 0,3 ms; no compensa sin medir lo que queda tras este cambio.
- **Juntar los envíos propios de la capa con las listas en un solo
  `ExecuteCommandLists`** (cada envío cuesta ~0,1 ms hasta que empieza):
  esos envíos salen antes a propósito, para que la cola tenga trabajo
  mientras se prepara el resto.
- **Optimizar `texture_send`, o cualquier otra etapa, para `not yet
  sent`**: sin saber si la tarjeta está vacía durante esa etapa (punto
  2).
- **El cerrojo de la alimentación**: sin valor anterior ni indicio de
  contención (punto 3).
- **`LARP_RADV_TRANSFER_QUEUE=1` por defecto**: experimental en Mesa
  (punto 4).

Sin comprobar:

- Todo lo de esta fase con el título y en un dispositivo real: ni las
  pruebas, ni la imagen, ni los tiempos, ni las líneas nuevas (las tres
  líneas de medida sí están activas con `LARP_CARD_TIMES`: si alguna
  saliera mal no cambia nada de lo que se envía; `LARP_CARD_TIMES=0` las
  quita todas).
- Windows (RTX 5070 Ti): que el driver de NVIDIA haga buffers
  «committed» de acceso no ordenado en `GPU_UPLOAD`, también por
  `CreateCommittedResource3`; la prueba del dispositivo lo dice, y si no,
  la capa sigue por la cola de copia. Y cuántos mapeos son (uno por
  objeto vivo).
- Cuánto tarda crear esos buffers (el host los entrega a cero): la
  creación ocurre en el primer uso de cada objeto, en un hilo que graba.

### El siguiente objetivo, por ganancia

1. `a submission not yet sent` (3,5 ms a 7.100 draws): con la línea
   nueva, o acortar la etapa que mande (candidata `texture sends`, 3,15
   ms) o constatar que es tiempo del título.
2. `sent and not begun` (2,45 ms): unos 1,5 son 15 envíos a 0,1 ms; el
   resto, los envíos que llegan con la cola vacía (0,4-0,56 ms cada
   uno), que bajan si baja el punto 1.
3. Las listas propias de la capa (3,4 ms): `uploads into texture objects`
   0,62 ms y las texturas de profundidad gemelas 0,40 ms.
4. Después, el render del título: unos 21 ms a 7.100 draws en esa
   tarjeta y resolución; lo decide el camino Vulkan (`docs/vulkan.md`) o
   la resolución interna.

## Fase 14: cuánto trabajo de tarjeta añade la traducción de shaders (auditoría y medida)

Encargo: decir con hechos si el DXIL que escribe el traductor hace trabajar
de más a la tarjeta, dónde, y dejar un plan de reescritura ordenado; con la
ampliación de mirar también la arquitectura (menos capas). **No se tocó
`crates/larp-shader/src`: nadie retraduce por esta fase y la imagen es la
misma.** Entra una herramienta de medida y este texto.

**Lo que falta, dicho primero: los shaders reales no se midieron.** La
sesión del PC de Linux («LinuxLarp») estuvo desconectada todo el rato
(`connection_status: disconnected`, último turno a las 05:23 UTC; el
encargo se le envió a las 06:02 y no lo recogió). Todos los números de
abajo son de los programas de prueba del repo (`tests/dxil_spirv`): dicen
cuánto cuesta cada instrucción y cada patrón, **no** cuánto pesa cada
patrón en el título. Los comandos exactos para medirlo están en «Cómo
medir los shaders reales».

### La herramienta

| Cambio | Interruptor | Comprobado |
|---|---|---|
| `cargo run --release -p larp-shader --example shader_cost -- [opciones] [rutas]` (`crates/larp-shader/examples/shader_cost/`). Por contenedor: instrucciones decodificadas del programa de consola por clase; instrucciones del DXIL emitido por tipo (binop, cast, select, phi, cada `dx.op` por nombre, las de 64 bits); con `--dxil-spirv` (o `LARP_DXIL_SPIRV`) las del SPIR-V que da el conversor de vkd3d-proton, y con `--spirv-opt` otra vez tras `spirv-opt -O`. Saca la proporción de «trabajo» por programa, percentiles, los peores, el histograma de opcodes de consola y de tipos de DXIL, y con `--fixtures --opcodes` lo que añade una instrucción de cada opcode. `--hash <16 dígitos>` elige programas por el nombre que les da el log. Solo imprime recuentos; los archivos temporales se borran | ninguno: es un ejemplo; la capa no lo ejecuta. Lee `LARP_SHADER_OPT` como el traductor | Aquí, sobre 729 programas de prueba. El contador de DXIL comprueba su propia numeración (cada llamada debe caer en una función: si no, se niega). `tools/check-windows.sh`, las pruebas de Linux y `dxil_spirv` (745 traducciones, las mismas) pasan |
| `tests/dxil_spirv/fixtures.rs`: los programas de un opcode, el ensamblado y la línea de comandos del conversor salen de `dxil_spirv.rs` para que el ejemplo los comparta | — | La prueba convierte las mismas 745 traducciones |

Qué se buscó antes: `larp translate` y `larp shader-info` cuentan
instrucciones de consola y resultados, nada del DXIL; el módulo emitido es
privado del crate. Para leer el DXIL: `llvm-dis` de LLVM 18 lo rechaza
(«Invalid ABI alignment, i8 must be naturally aligned», por el data layout
de DXIL); `llvm-bcanalyzer -dump` sí lo lee, y de sus registros se cuenta.
El desensamblador de dxc no está en Linux.

Límites de la medida: es **estática** (una instrucción en un bucle cuenta
una vez, igual que una tras una rama que no se toma) y cuenta
instrucciones, no tiempo. «Trabajo» excluye lo que ninguna tarjeta
ejecuta: en consola `mov`, esperas y fin; en DXIL bitcast, phi,
extractvalue, handles y saltos incondicionales. El SPIR-V cuenta como
carga cada lectura del handle en el array «bindless», que NIR no ejecuta
como carga: su columna de memoria está inflada (lo dice `spirv-opt`, que
la baja de 9.496 a 5.372 sin tocar la aritmética).

### 1. Cómo está hecho el traductor, y qué NO pasa

Lo que se sospechaba y el código desmiente:

- **No hay registros como memoria.** El IR es SSA uno a uno
  (`ir.rs:1-12`: cada dword de registro es una variable, cada escritura un
  valor nuevo, phis en las uniones) y el DXIL sale igual: cada dword un
  `i32`, las operaciones de coma flotante con `bitcast`
  (`emit/lower.rs:1-7`). No se emite ningún `alloca` (no hay ninguno en
  `emit/`); memoria local solo para el LDS del título.
- **El control de flujo se conserva.** `structure.rs:1-13`: el grafo
  mantiene su forma; las máscaras de carriles pasan a booleanos por
  carril y una rama sobre la máscara es una rama del carril. Solo lo que
  no se puede probar queda como guarda (`if` por instrucción,
  `lower.rs:5513`, `6054`).
- **Hay optimizador propio y está activo.** `emit/bitcode/opt.rs:1-41`:
  código muerto, plegado de constantes enteras e identidades, una
  instrucción por valor (CSE por dominancia), hechos de rama, una lectura
  por lugar dentro de un bloque, y lecturas de búferes que el programa no
  puede cambiar subidas al bloque dominante. `LARP_SHADER_OPT`
  (`emit/mod.rs:176-197`), por defecto todo. Medido: sin pasadas los 729
  programas tienen 31.304 instrucciones de trabajo; con ellas 18.428
  (−41 %).
- **Un optimizador genérico detrás no recupera nada.** `spirv-opt -O`
  sobre el SPIR-V de los 729: aritmética 18.242 → 18.205 (−0,2 %). Y el
  código de consola ya viene optimizado por su compilador: lo que se
  traduce uno a uno no tiene CSE ni código muerto que encontrar.
- **La aritmética común es 1:1.** Lo que añade una instrucción (trabajo
  DXIL): `v_add_f32`, `v_sub_f32`, `v_mul_f32`, `v_fma_f32`, `v_rcp_f32`,
  `v_rsq_f32`, `v_sqrt_f32`, `v_floor_f32`, `v_cvt_*32*`, `v_and/or/xor`,
  `v_add_nc_u32`, `v_mul_lo_u32`: **1**. `v_mad_f32`, `v_cndmask_b32`,
  desplazamientos de 32 bits (el `and 31`), `v_max/min_u32`: 2.

Lo que sí hace más trabajo que el original (coste por unidad medido en los
programas de prueba; la frecuencia en el título, sin medir):

| # | Patrón | Dónde | Coste medido (trabajo DXIL) |
|---|---|---|---|
| P1 | **Descriptor de una tabla**: el dword de usuario (`cbufferLoadLegacy`), dirección/32, lectura del dword de la lista de ranuras del host en un búfer raíz (`SLOT_TABLES`), bit «en el heap» y select, `UMin` contra el límite del heap, `createHandleFromHeap` + `annotateHandle`. Se hace una vez por bloque y la pasada de reutilización lo deja en una por dominancia | `lower.rs:9851` (`heap_index`), `9895-9932` (`heap_slot`), `9320` (`in_heap`), `shader.rs:691-730` (`heap_handle`), caché por bloque `lower.rs:9065-9080` | Programa mínimo (una tabla, un `buffer_store_dword`): 2 instrucciones de consola → 16 de trabajo + 8 handles; 29 en SPIR-V |
| P2 | **Acceso a búfer por vista**: otra lectura de un búfer raíz (`SLOT_SHIFTS`: bytes que la vista del host empieza antes) con `UMin`, suma, comparación de desborde y select; para vistas elegidas del heap otra más (`SLOT_STRIDES`) | `lower.rs:9671-9743` (`view_shift`, `shift_at`, `shifted`), `9622` (`slot_word`) | ~11 por carga o almacenamiento crudo; ~6,5 por atómica |
| P3 | **Constantes**: las de una tabla se leen como filas de 16 bytes de una vista cruda de todo el heap (`rawBufferLoad`), no de un CBV; un dword de CBV raíz con desplazamiento calculado cuesta 3 comparaciones y 3 selects para elegir componente | `lower.rs:9379-9466`, `8630-8652` | 1 carga por fila usada (como la consola: `s_buffer_load`), más la suma de base |
| P4 | **Formatos de búfer convertidos en el shader** (`tbuffer_load_format_*`: el traductor lee bytes y convierte; la consola lo hace en la unidad de memoria): unorm/snorm exactos, 2_10_10_10, mitades | `lower.rs:8663` (`format_load`), `8829`, `8879` | ~22 por carga con formato |
| P5 | **Memoria del título por dirección** (`global_load/store`, `s_load` por puntero, nodos del BVH): página = dirección/64 KiB, `UMin`, lectura del directorio (búfer raíz `SLOT_MEMORY`), rama que anota la página que falta (`SLOT_FAULTS`), handle no uniforme del heap, y ramas para los grupos que cruzan página | `lower.rs:4246-4312` (`memory`), `4319`, `4417` | 36-48 por acceso |
| P6 | **Semántica exacta de la consola que DXIL no tiene**: `v_max/min_f32` (−0 < +0: FMax + 5), `v_mul_legacy`/`v_mad_legacy` (0·x = 0: +4), `v_med3_f32` 14, `v_max3/min3_f32` 10-12, `v_bfe_u32` 9, `v_bfe_i32` 16, `v_sin/cos_f32` 9, `v_cmp_class` 10 | `lower.rs:4880-4894`, `5125-5136`, `5047`, `5002`, `5086` | lo dicho, por instrucción |
| P7 | **Cubos, dos veces**: `v_cubeid/sc/tc/ma` se calculan como en la consola (10-15 cada una, ~53 las cuatro) y luego el muestreo reconstruye la dirección para el muestreador del host, que vuelve a elegir cara | `lower.rs:10206`, `13531` (`cube_direction`) | ~53 + la reconstrucción por muestreo de cubo |
| P8 | **Medias precisiones (f16) emuladas sobre bits**: cada operación f16 convierte, opera en f32 y redondea a mano | `lower.rs:4916-5000` (`f16_bits`), `11352` (`valu16`), `10730` | 45-65 por operación (`v_add_f16` 50, `v_cvt_pkrtz_f16_f32` 54, `v_cvt_f16_f32` 45) |
| P9 | **64 bits**: `v_mul_hi_*` (zext, mul i64, shift, trunc: 5, todas de 64), desplazamientos y comparaciones de 64 bits (8-11) | `lower.rs:5104-5116`, `7750` | 5-11, en `i64` |
| P10 | **Contador en cada bucle** (límite 128 píxel / 256 vértice / 4.096 cómputo): suma y comparación por iteración | `lower.rs:14645-14680` | 2 por iteración (dinámico: la medida estática lo cuenta una vez) |
| P11 | **Guardas**: instrucción con efecto cuya EXEC no se pudo probar → rama + phi | `lower.rs:5513`, `6054-6080` | 1 rama + phis por instrucción guardada |
| P12 | **wave64 en hosts de 32 carriles**: las dos mitades se intercambian valores por memoria de grupo y barreras | `lower.rs:5334` (`exchange_halves`), `emit/mod.rs:541-640` | No aplica a la RX 9060 XT (RADV da subgrupos de 64, `docs/vulkan.md` sección 4); sí a NVIDIA |
| P13 | **Prueba de nodo de trazado de rayos** (`image_bvh_intersect_ray`) como DXIL en línea, con P5 por nodo; los recorridos listados se sustituyen por consultas de rayos del host | `emit/intersect.rs:1-25`, `emit/rayquery.rs`, `emit/sites.rs` | Sin programa de prueba que lo cuente aquí |
| P14 | **Variante de máscara por quad**: sin prueba de profundidad antes del programa | `lower.rs:2198-2204`, `2474-2487` | Solo en draws con máscara de quad del título; frecuencia sin medir |

Lo que es **más barato** traducido: la interpolación (`v_interp_p1/p2`,
dos instrucciones por canal en consola) pasa a `loadInput` y la hace el
interpolador del host (`lower.rs:12351`); un programa de píxel de prueba
que solo interpola y exporta sale en ×0,89.

Distribución en los 729 programas de prueba (no representativa: 696 son
el mismo marco con una instrucción): trabajo DXIL sobre trabajo de consola
p50 ×3,6, p90 ×7,2, máximo ×31,8 (los dos programas de P5). Programas
escritos enteros: píxel ×0,9 a ×3,6; cómputo con imágenes ×1,6; con
búferes crudos ×8,9; con formatos ×10,4. El factor lo pone el acceso a
recursos, no la aritmética.

### 2. Qué pasa después de emitir

- **dxil-spirv no optimiza.** No enlaza el optimizador de SPIRV-Tools
  (ninguna aparición de `Optimizer` en su código ni en
  `vkd3d-proton/libs/vkd3d-shader`); estructura el control de flujo y
  traduce.
- **Marca las operaciones de coma flotante como no contraíbles.** Nuestro
  DXIL no lleva banderas «fast» (ninguna en `emit/bitcode.rs`); dxil-spirv
  decora entonces cada `fadd/fsub/fmul/fdiv` con `NoContraction` (o el
  modo equivalente de float controls 2):
  `dxil-spirv/opcodes/opcodes_llvm_builtins.cpp:695` y `3251-3262`,
  `dxil_converter.cpp:8942-8953`. Es lo que mantiene los bits de la
  consola (el antecedente del FMA) y cuesta poco: el compilador de la
  consola ya fusionó lo que quiso (`v_fma_f32` existe en el código y va a
  `FMad`, `lower.rs:10354`).
- **RADV sí optimiza, en bucle hasta punto fijo**: copy-prop, DCE, CSE,
  `nir_opt_if`, `nir_opt_peephole_select` (aplana ramas de hasta 8
  instrucciones), plegado de constantes, `nir_opt_algebraic`,
  desenrollado de bucles (`src/amd/vulkan/radv_shader.c`,
  `radv_optimize_nir`, leído en la rama principal de Mesa por un espejo en
  GitHub, commit `5c23a0ad`; **no en la etiqueta 26.3.1 del usuario**).
- **Lo que NIR no puede quitar**, porque depende de datos de ejecución:
  las lecturas de las tablas del host (P1, P2, P5), los `UMin` contra
  límites, los selects de desborde, la conversión de formatos (P4), la
  semántica exacta (P6-P9) y el contador de bucles (P10; además impide
  desenrollar por conteo cuando la salida real no es constante).

### 3. La cadena entera, y qué se pierde en cada salto

Por shader:

| Salto | Qué se pierde o se añade |
|---|---|
| GFX10 → IR (`ir.rs`, `structure.rs`) | Nada de información: SSA uno a uno. Se **gana** el control de flujo por carril. Se pierde que la consola ejecuta por onda: lo que es uniforme en la onda (cargas escalares, descriptores) se recalcula por hilo |
| IR → DXIL (`emit/lower.rs`) | Tipos: todo `i32` con bitcasts (gratis en NIR). Descriptores: la consola carga 8 dwords y la unidad de texturas los usa; aquí P1-P3. Punteros: P5. Formatos: P4. Semántica: P6-P9 |
| DXIL → SPIR-V (dxil-spirv) | Reestructura el control de flujo (el nuestro ya es reducible). Handles «bindless»: cada uso es índice + carga del descriptor del array. Las vistas raíz (nuestras tablas) son direcciones crudas en AMD (`vkd3d: state.c:536-598`, `VKD3D_RAW_VA_ROOT_DESCRIPTOR_*`). En los programas de prueba el trabajo sube de 18.428 a 27.941 instrucciones, casi todo cargas de handles |
| SPIR-V → NIR → ACO (RADV) | Recupera lo redundante de los dos saltos anteriores; no lo de la tabla de arriba |

Por draw (resumen; el inventario completo está en `docs/vulkan.md`,
secciones 3 y 4):

| Salto | Qué se duplica |
|---|---|
| D3D12.X → capa | La memoria del título se copia a búferes del host (fases 2, 12, 13); cada tabla de descriptores del título se convierte en una lista de ranuras del host que el shader lee (`tablefill.rs`, `draw.rs` `table_lists`; P1); las texturas se «detilean» (`carddetile.rs`) y las de profundidad tienen gemela |
| capa → D3D12 del host → vkd3d-proton | Cada llamada cruza otra capa de CPU (perf dio vkd3d-proton 2,3 % de CPU: no es ahí). Los estados y barreras ya tienen forma de Vulkan |
| vkd3d-proton → Vulkan | Heap «bindless» de 2^21; pipelines por estado |

### 4. Conclusión honesta

- **La hipótesis «el traductor infla todo el código» no se sostiene para
  la aritmética**: es 1:1, ya optimizada, y ni nuestro optimizador ni uno
  genérico tienen qué quitar. Reescribir el emisor como «IR SSA +
  pasadas» es reescribir lo que ya existe.
- **El sobrecoste que sí añade la traducción está en el acceso a
  recursos** (P1, P2, P5: lecturas dependientes extra y límites por cada
  descriptor, búfer y puntero) **y en familias concretas de
  instrucciones** (P4, P6-P9). Son costes repartidos por todos los
  shaders, que es lo que la medida de tarjeta muestra (ningún shader
  domina). Cuánto es en milisegundos **no se sabe**: falta la frecuencia
  en los shaders reales y falta una medida en tarjeta.
- **No se puede afirmar todavía ni que la traducción sea el problema ni
  que no lo sea.** Lo que sí se puede afirmar: si lo es, no se arregla
  con un optimizador ni con otro IR, sino cambiando cómo se enlazan
  descriptores y memoria, que es en parte arquitectura.

### 5. Plan, por ganancia / coste / riesgo

Todo paso obliga a retraducir (toca `crates/larp-shader/src`) salvo los
pasos 0. Cada uno entra con interruptor en `larp_shader::SWITCHES`,
apagado, y se verifica en GPU real contra el camino actual: en cómputo,
búfer de salida **byte a byte** (`emit/buffer_tests.rs` ya lo hace por
programa); en píxel, imagen byte a byte donde el cambio no toca coma
flotante, y donde la toca se declara la tolerancia antes.

| Orden | Paso | Ganancia esperada | Cómo se verifica | Coste / riesgo |
|---|---|---|---|---|
| 0a | **Medir los shaders reales** con `shader_cost` (abajo) | Ninguna; decide todo lo demás: da el peso de cada patrón (histograma de opcodes y de `dx.op` en los 11 programas pesados y en todos) | — | Diez minutos en el PC de Linux. Sin riesgo |
| 0b | **Medir lo que ejecuta la tarjeta**: `RADV_DEBUG=shaderstats` existe (`src/amd/vulkan/radv_instance.c`, «dump shader statistics»): instrucciones finales de ACO por shader, para comparar con el tamaño del código de consola de los mismos 11 | Ninguna; convierte «instrucciones DXIL» en «instrucciones de la tarjeta» | — | Una sesión con caché de pipelines vacía para esos shaders. Qué imprime exactamente, sin comprobar |
| 0c | **A/B de tarjeta por patrón sin el juego**: un programa de prueba de cómputo por patrón (P1, P2, P5) ejecutado N veces con timestamps en las pruebas del dispositivo, variante actual contra variante candidata | Da los ms por acceso que hoy no hay | El propio A/B | Pequeño; solo pruebas |
| 1 | **P1/P2 local: límites y selects fuera del shader.** Que el host garantice lo que hoy se comprueba por acceso: listas siempre con ranura válida (sin `UMin`), `SLOT_SHIFTS` a 0 donde la vista empieza en su sitio (y el traductor sin el select de desborde cuando el desplazamiento es constante) | 4-6 instrucciones menos por descriptor y por acceso a búfer en todos los shaders; no quita la lectura dependiente | Byte a byte en cómputo; imagen byte a byte en píxel (no toca coma flotante) | Medio; riesgo: un índice fuera de rango que hoy cae en la ranura nula pasaría a leer otra vista. Retraduce |
| 2 | **P1 de raíz: tablas nativas.** Que el traductor declare las vistas de una tabla como rangos de la firma raíz (`createHandleFromBinding` con índice) y la capa copie los descriptores contiguos al llenar la tabla, en vez de la lista de ranuras | Quita una lectura dependiente por descriptor y el trabajo de P1; a cambio, CPU por draw (copiar descriptores: `tablefill.rs` dice que el título llena una tabla entera por flush) | A/B de 0c primero; luego imagen byte a byte | Grande: cambia `draw.rs`/`descriptor/host.rs` y el traductor a la vez. Riesgo: CPU por draw, que ya es el otro cuello (fase 11). No hacerlo sin 0a y 0c |
| 3 | **P6/P7 locales.** `v_max/min_f32` sin el arreglo de ±0 donde un operando es constante distinta de cero o el resultado solo va a un `max/min` o comparación; cubos: usar la dirección original cuando `v_cube*` solo alimenta un muestreo (saltarse ida y vuelta) | Hasta 5 por `max/min` y ~50 por muestreo de cubo; peso según 0a | `max/min`: bit a bit (es una prueba de casos); cubos: imagen con tolerancia declarada (la cara la elige el host) | Pequeño-medio. Retraduce |
| 4 | **P5: memoria del título por puntero real.** Solo en un camino Vulkan propio: `bufferDeviceAddress` más un búfer disperso que refleje el espacio de direcciones del título dejaría `global_load` en una carga | 36-48 → ~2 por acceso, en los programas que recorren estructuras | Byte a byte en cómputo | Es arquitectura (etapas 1-3 de `docs/vulkan.md`). En D3D12 no hay equivalente |
| 5 | **Emitir SPIR-V directo desde el IR** (camino Vulkan) | Por sí solo, **casi nada en tarjeta**: lo que dxil-spirv añade (cargas de handles) NIR ya lo quita, y la aritmética es la misma. Vale por lo que habilita: el paso 4, enlazar tablas como conjuntos o desplazamientos de un búfer de descriptores (P1 sin lista), y quitar dxil-spirv del arranque | Cómputo byte a byte contra el camino D3D12 en la misma tarjeta (la etapa 1 de `docs/vulkan.md`) | Muy grande: `lower.rs` son 15.600 líneas atadas a `dx.op`. Escritor: `rspirv` (crate, existe; sin evaluar más); validación: `spirv-val` |

Optimizadores que se miraron para enchufar, y por qué no:

- `spirv-opt` (SPIRV-Tools, ya vendido con dxil-spirv): medido, −0,2 % de
  aritmética. No.
- LLVM `opt`: LLVM 18 no abre nuestro DXIL (medido con `llvm-dis`); haría
  falta la LLVM 3.7 de dxc. Y haría lo que ya hacen `opt.rs` y NIR. No.
- NIR/Mesa: ya corre sobre el resultado en el PC de Linux; no es una
  biblioteca que se pueda enlazar aparte. No aplica.
- `naga` (crate): traductor entre lenguajes de shader de wgpu, sin
  optimizador que añada nada aquí; no se evaluó más.

### Por dónde empezar

Por 0a, 0b y 0c: son baratos y hoy no hay ni un número de tarjeta que
diga cuánto cuesta un patrón. Después el paso 1 si los `dx.op` de
descriptores dominan los 11 programas pesados, o el 3 si dominan
`max/min`, cubos o formatos. El paso 2 y los 4-5 solo con esos números
delante: son los que pueden mover milisegundos de verdad y también los
que pueden costar CPU por draw o meses.

### Cómo medir los shaders reales

En el PC de Linux (compila solo un ejemplo nativo; no toca `larp.exe` ni
un juego en marcha; con juego en marcha, `nice -n 19` y `--jobs 4`).
Necesita `llvm-bcanalyzer` (paquete `llvm`); `dxil-spirv` y `spirv-opt`
son opcionales.

```
cd /home/joy/GTA6/Larp && export PATH="$HOME/.cargo/bin:$PATH"
git pull --ff-only origin main
cargo build --release -p larp-shader --example shader_cost
. ~/.config/larp/linux.env; X=./target/release/examples/shader_cost
find "$LARP_GAME_DIR" -type f -size -2000M -print0 | while IFS= read -r -d '' f; do
  [ "$(head -c4 "$f" 2>/dev/null)" = SGD5 ] && printf '%s\n' "$f"; done > /tmp/sgd5-files.txt
# todos, resumen
xargs -d '\n' -a /tmp/sgd5-files.txt $X --worst 30 > ~/.local/share/larp/shader-cost-all.txt 2>&1
# los once más pesados medidos (fase 13)
xargs -d '\n' -a /tmp/sgd5-files.txt $X --hash 59b1ba494f18c894 --hash 659fe9cae59dbd88 \
  --hash 7115e46a79c78f98 --hash 7c649c422f6208e4 --hash 11f05e25425baf60 --hash 64ea0f3428db6a24 \
  --hash 191ecaed66eea3b1 --hash 2dc364df5d3278b8 --hash 71883e40620a567a --hash 34fb51b8a0312e82 \
  --hash 6d7fe7745ab9c6d8 > ~/.local/share/larp/shader-cost-heavy.txt 2>&1
# sin las pasadas de limpieza, para ver cuánto quitan en el título
LARP_SHADER_OPT=0 xargs -d '\n' -a /tmp/sgd5-files.txt $X --worst 5 > ~/.local/share/larp/shader-cost-noopt.txt 2>&1
```

Si no hay archivos SGD5 sueltos, pasar la carpeta del juego entera. El
hash es el del log (`pipeline.rs:101`: los 16 primeros dígitos del BLAKE3
del contenedor); la caché de traducciones no guarda el programa original
(`shader_cache.rs`), por eso se leen los archivos del título. Qué mirar:
en `shader-cost-heavy.txt`, por programa, «console by name» (¿hay
`v_cube*`, `v_max/min_f32`, `tbuffer_load_format`, `global_load`,
`*_f16`?) y «DXIL by kind» (¿cuántos `createHandleFromHeap`,
`rawBufferLoad`, `UMin`, `select` frente a `sample*` y aritmética?); en
`shader-cost-all.txt`, la proporción por etapa y los percentiles.

### No se hizo, y por qué

- **Medir los shaders reales**: sesión del PC de Linux desconectada.
- **Cambiar la traducción**: fuera del encargo, y sin 0a-0c sería otra
  vez un cambio sin número.
- **Recuento del NIR o del código final de ACO**: Mesa no trae una
  herramienta instalada que compile un SPIR-V suelto; el camino es 0b.
- **Auditar `larp-gpu` línea a línea** (el heap alimentado, las gemelas de
  profundidad, el «detile»): se leyeron las cabeceras de `tablefill.rs`,
  `descriptor/host.rs`, `byteviews.rs`, `halves.rs` y `carddetile.rs`
  para la cadena por draw; su coste de tarjeta ya está medido en la fase
  13 (3,4 ms de listas propias) y no es código de shader traducido.
- **Leer `lower.rs` entero** (15.600 líneas): se leyeron las funciones
  citadas y las que la medida señaló; puede haber patrones menores sin
  listar (los muestreos de `image`, `lower.rs:12642`, se miraron por
  encima: van uno a uno salvo cubos, desplazamientos fuera de rango y
  `gather` con nivel).

Sin comprobar: todo peso en el título; todo tiempo de tarjeta; que
`RADV_DEBUG=shaderstats` imprima instrucciones por shader en Mesa 26.3.1
bajo Proton; las pasadas de NIR en la etiqueta exacta del usuario; el
coste en CPU del paso 2.

## Fase 15: menos instrucciones en la traducción, con prueba de igualdad bit a bit

Encargo: empezar ya a reescribir lo que la fase 14 señaló («cómo llega
cada shader a sus texturas, búferes y memoria»), sin esperar más medidas,
pero con una condición que no admite excepciones: cada cambio entra con
prueba de equivalencia (el antecedente es el FMA fusionado, que rompió la
imagen sin que ninguna prueba lo viera). **Todo lo que entra en esta fase
da los mismos bits que antes para cualquier entrada, y eso está ejecutado,
no razonado.** Toca `crates/larp-shader/src`: todos retraducen sus shaders
en el siguiente arranque, una vez (un solo bloque).

### La medida que faltaba en la fase 14 (llegó durante esta)

El PC de Linux volvió y ejecutó los encargos pendientes en `7f3d7db`,
con el juego cerrado: las pruebas de dispositivo de la fase 13 bajo
Proton (todas pasan; `mapped card buffers tested: 6 of 6`), el build real
y `shader_cost` sobre `shaders.rpf` y el ejecutable (25.904 contenedores,
25.699 contados; sin `dxil-spirv` en ese PC: no hay columna SPIR-V).
Salidas en `~/.local/share/larp/shader-cost-{all,heavy,noopt}.txt` de ese
PC. Lo que dicen:

| Qué | Medido |
|---|---|
| Trabajo DXIL sobre trabajo de consola, los 25.699 programas | ×2,62 (p50 ×2,65, p90 ×3,97, p99 ×5,41, máx. ×37,45). Sin las pasadas de limpieza, ×3,78 |
| Por etapa | vértice ×3,03, píxel ×2,49, cómputo ×2,47, malla ×3,13 |
| Los 11 programas pesados de la fase 13 | ×4,11 en conjunto: tres de píxel (`7115e46a…`, `659fe9ca…`, `59b1ba49…`) en ×20-22; los otros ocho entre ×2,0 y ×4,4 |
| La instrucción de consola más frecuente | `v_mul_legacy_f32`: 5.915.527 de 43,8 M (la multiplicación corriente, `v_mul_f32`, 379.127). Cada una son 5 de trabajo en DXIL (el producto, dos comparaciones con cero, un `or`, un `select`): del orden de 23 M de los 95,1 M de trabajo DXIL |
| Los tipos de DXIL más frecuentes | `select` 15,6 M, `fcmp` 8,6 M, `FMad` 7,1 M, `fmul` 7,0 M, `icmp` 6,6 M, `add` 6,4 M, `or` 6,4 M, `and` 5,7 M, **`UMin` 4,66 M**, `lshr` 4,5 M, `rawBufferLoad` 4,2 M |
| Qué tienen los tres de ×20 | Medias precisiones: `v_mul_f16` 29, `v_cvt_f16_f32` 25, `v_pack_b32_f16` 23, `v_fmac_f16` 18, `v_add_f16` 15, `v_pk_fma_f16` 13… (P8 de la fase 14: 45-65 por operación) |

Corrige la fase 14 en dos cosas: en el título el factor medio es ×2,6, no
el ×4,6 de los programas de prueba; y el peso no está en P1/P2
(descriptores y búferes: los `UMin` son el 4,9 % del trabajo) sino en
**P6 (`v_mul_legacy`) para todos los shaders y en P8 (f16) para los más
pesados de píxel**.

### Lo que entra

Tres bits nuevos de `LARP_SHADER_OPT` (el interruptor de las pasadas de
limpieza, que ya está en `larp_shader::SWITCHES` y cuyo valor leído entra
en la clave de la caché de traducciones, `shader_cache.rs:80-89`: A/B no
mezcla shaders). Sin la variable, todos activos.

| Cambio | Interruptor | Comprobado |
|---|---|---|
| **Pasada `BITS` (128)**, `emit/bitcode/opt.rs` (`known`, `decided`). Lo que se sabe de los bits de un valor de 32 bits antes de ejecutar (los de una constante; los que dejan un `and`, un `or`, un desplazamiento por constante, una suma, un `select`, un `UMin`) decide una instrucción sobre él: un `UMin` con una cota bajo la que el valor ya está es el valor; una comparación entera con una sola respuesta es esa respuesta; el bit alto desplazado y comparado con 0 es una comparación de signo. Quita: el `UMin(…, 2^31-64)` de cada lectura de las tablas del host (`SLOT_TABLES`, `SLOT_SHIFTS`, `SLOT_STRIDES`, el directorio de memoria: el desplazamiento es un índice ya acotado por 4 u 8); el `UMin` al final del heap de un índice que ya pasó el del final de las ranuras del título; el arreglo de ±0 de `v_max/min_f32` cuando un operando es una constante distinta de cero (la pregunta «¿son ceros los dos?» tiene una respuesta); el `lshr 31` + `icmp` del bit «está en el heap» (queda un `icmp slt`); parte de `v_bfe` | `LARP_SHADER_OPT` sin el bit 128 (p. ej. `895`) | `spirv_run` (abajo): 2.112 traducciones distintas, 382.848 ejecuciones por lado, iguales. Ningún invariante del host: es aritmética sobre constantes de la propia traducción |
| **`SLOT` (256)**, `lower.rs` `listed_shift`. Donde el heap del host acaba en el último dword de la tabla de desplazamientos (2^21 vistas: AMD, y la RX 9060 XT del usuario), el desplazamiento de una vista de shader leída por una lista se lee en la ranura de la que se hace el handle (`UMin(ranura, fin del heap)`, la misma instrucción) y no en `UMin(palabra, 2^21-1)` aparte. Es el mismo dword salvo cuando la palabra nombra bytes del heap, y entonces el dword leído no se usa | sin el bit 256 | `spirv_run` con los límites de un heap de 2^21. Tampoco depende del host: la condición (`view_heap_limit() == SLOT_STRIDES_COUNT - 1`) se mira al traducir. En hosts de 1.000.000 de vistas (NVIDIA) no cambia nada |
| **`HALF` (512)**, `lower.rs` `f16_bits_short`. El redondeo de un resultado f32 a f16 sobre los bits, que hacen todas las operaciones de media precisión, por un solo camino para mitades normales y denormales (la mantisa con su bit oculto, desplazada 13 o más y redondeada, más el exponente) en vez de calcular los dos y elegir. 15 instrucciones menos por operación f16 (`v_add/mul/fmac_f16` 50 → 35, `v_cvt_f16_f32` 45 → 30). De paso no deja desplazamientos por 32 o más en la rama no elegida | sin el bit 512 | **Todos los f32, los dos modos de redondeo**: `tests/f16_rounding.rs` compara las dos fórmulas para los 2^32 valores (26 s en release; 0 diferencias). Que el código emitido es esa fórmula: `spirv_run` ejecuta los 171 programas de opcodes f16 por las dos traducciones con 1.920 valores alrededor de cada borde de una mitad además de los generales |
| `shader_cost --view-heap <ranuras>`: traduce con los límites que pone `larp-gpu` para un heap de ese tamaño, para contar lo que el host traduce de verdad | — | Tabla de abajo |

### Recuento (`shader_cost --fixtures`, 729 programas de prueba)

Trabajo DXIL / trabajo SPIR-V tras `dxil-spirv`; consola 4.028.

| `LARP_SHADER_OPT` | sin límites (offline) | heap de 2^21 (AMD) | heap de 1.000.000 (NVIDIA) |
|---|---|---|---|
| 127 (antes) | 18.428 / 27.941 | 18.455 / 27.968 | 19.168 / 28.681 |
| 255 (+`BITS`) | 16.247 / 26.463 | 16.272 / 26.488 | 16.984 / 27.200 |
| 383 (+`SLOT` solo) | 18.428 / 27.941 | 18.455 / 27.968 | 19.168 / 28.681 |
| 639 (+`HALF` solo) | 17.591 / 27.104 | 17.618 / 27.131 | 18.331 / 27.844 |
| sin variable (todo) | **15.410 / 25.626** | **15.432 / 25.648** | **16.147 / 26.363** |

−16,4 % de trabajo DXIL en los programas de prueba (×4,57 → ×3,83). Los
`dx.op` de handles no cambian (5.791): no se quitó ningún handle. `UMin`
en el heap de 2^21: 3.009 → 1.668. `SLOT` ahorra 3 instrucciones aquí (los
programas de prueba casi solo escriben por vistas de escritura, que ya
compartían el `UMin`). **Estos porcentajes no son los del título**: los
de allí están abajo.

### Recuento en los shaders del título, y pruebas en la tarjeta (PC de Linux, `6b1eff3`)

Juego cerrado. `./linux/build.sh` rc 0 (37 s), `./linux/run.sh --dry-run`
rc 0 (`0 missing`); las pruebas de Linux pasan; `f16_rounding --ignored`
pasa (14 s). `shader_cost --view-heap 2097152` sobre `shaders.rpf` y el
ejecutable, las seis ejecuciones con rc 0 (salidas en
`~/.local/share/larp/shader-cost-f15-*.txt` de ese PC):

| | `LARP_SHADER_OPT=127` | 255 (+`BITS`) | 639 (+`HALF`) | sin variable |
|---|---|---|---|---|
| Los 25.699 programas: trabajo DXIL (consola 36.247.758) | 96.050.888, ×2,65 | — | — | **91.820.757, ×2,53** (−4,4 %) |
| … `UMin` | 5.561.538 | — | — | 4.270.326 |
| … máximo por programa | ×37,55 | — | — | ×26,52 |
| Los 11 pesados: trabajo DXIL (consola 23.558) | 97.727, ×4,15 | 95.998 | 86.597 | **84.736, ×3,60** (−13,3 %) |
| `7115e46a79c78f98` (píxel) | 11.099, ×22,46 | | | 7.938, ×15,79 (−28 %) |
| `659fe9cae59dbd88` (píxel) | 12.370, ×21,99 | | | 8.849, ×15,47 (−28 %) |
| `59b1ba494f18c894` (píxel) | 12.270, ×20,38 | | | 8.798, ×14,35 (−28 %) |
| `71883e40620a567a` (cómputo) | 6.413, ×4,42 | | | 5.561, ×3,74 (−13 %) |
| `6d7fe7745ab9c6d8` (cómputo) | 31.133, ×3,52 | | | 30.590, ×3,43 |
| Los otros seis | ×2,02 a ×2,88 | | | ×1,96 a ×2,75 |

Los handles no cambian (`createHandleFromHeap` 869.031 → 869.009 en
todos; 793 en los 11). Son instrucciones estáticas de DXIL, no tiempo.

**En la RX 9060 XT, bajo Proton** (las pruebas de dispositivo de
`larp-shader`, `emit::buffer_tests`, construidas con `cargo xwin test -p
larp-shader --lib --no-run` y ejecutadas con umu-run, que comparan lo
que deja cada programa con los bytes de la consola): **22 pasan con
`LARP_SHADER_OPT=127` y las mismas 22 sin la variable**. `spirv_run` no
se ejecutó en ese PC: no tiene `dxil-spirv`.

### La prueba de equivalencia (`tests/spirv_run.rs`)

Qué se buscó antes: el repo no tiene intérprete del IR ni del DXIL
(`opt.rs` solo se prueba por determinismo; `emit/buffer_tests.rs` ejecuta
en D3D12, solo Windows); `amber` (Google) no está empaquetado en Ubuntu
24.04. Sí lo está `lavapipe` (`mesa-vulkan-drivers` 25.2.8, Vulkan por
CPU), y `ash` ya estaba en el `Cargo.lock` (`apps/larp`). La prueba:

- Traduce los programas de cómputo de `dxil_spirv` (696 de un opcode y
  los escritos) con dos ajustes de `LARP_SHADER_OPT` (por defecto 127
  contra 1023; `LARP_RUN_OLD`/`LARP_RUN_NEW` para otros), en un proceso
  hijo cada uno porque la variable se lee una vez por proceso; convierte
  cada DXIL con `dxil-spirv` y ejecuta los dos en el mismo dispositivo
  Vulkan con las mismas entradas; compara byte a byte todo lo que un
  programa puede escribir (las 48 vistas, la vista del heap, el búfer de
  faltas, las vistas raíz del título).
- Entradas: para los de un opcode, 26 números que la aritmética trata
  aparte (±0, denormales, infinitos, NaN quietos y señalizadores,
  desplazamientos 31/32/33…) por parejas y aleatorios; para los escritos,
  índices y desplazamientos pequeños y otros que ningún búfer tiene.
- **Estados del host, incluidos los que un host no produce**: ranuras sin
  desplazamiento; con desplazamientos de 0 a 12 bytes; bytes nombrados
  por su sitio en la vista del heap; mezcla; **ranuras más allá del
  heap**; **sitios más allá de la vista del heap**; **desplazamientos
  cerca de 2^32**. Un clamp que se quite tiene que haber estado bajo su
  cota también ahí.
- Tres configuraciones de límites: ninguna, heap de 2^21 y de 1.000.000.
- Resultado aquí (llvmpipe, LLVM 20.1.2): **2.112 traducciones que
  difieren entre los dos ajustes, 382.848 ejecuciones por lado, todas
  iguales**; 24 traducciones idénticas en bytes; no ejecutadas: 12 que
  muestrean o leen imágenes (compartirían el enlace de los búferes en
  este arnés) y 21 que preguntan a su onda o son de ondas de 64 (las
  ondas de lavapipe son de 8 carriles; esas traducciones son para hosts de
  32 o 64 y allí dan resultados distintos de una ejecución a otra, lo
  mismo la vieja que la nueva).
- Que la prueba muerde: con el `UMin` de las lecturas quitado sin prueba
  (mutante), el proceso muere de un fallo de segmento en los estados
  fuera de rango; con la constante de redondeo de `f16_bits_short`
  cambiada, 36 programas f16 dan diferencias.

Qué no es: no compara con la consola (eso son los bytes esperados de
`buffer_tests.rs`, en D3D12 y tarjeta real) ni ejecuta en la tarjeta del
usuario; los enlaces son los del arnés (toda vista raíz como dirección),
no los de vkd3d-proton.

### Lo que NO se quitó, y por qué (P1/P2 por invariante del host)

El plan de la fase 14 proponía quitar del shader lo que el host garantiza
(el `UMin` de cada handle sacado de una lista; la comprobación de
desborde y el `UMin` final de un acceso con desplazamiento constante). Se
miró quién garantiza cada cosa en `larp-gpu`, y **el invariante no se
sostiene hoy**:

- Las palabras de una lista las escribe el host y son ranuras del heap o
  sitios en la vista del heap (`draw.rs` `stage_lists`, 4974-5258; lo que
  pasa del tamaño de la tabla se rellena con la ranura nula,
  `draw.rs:5116-5118`). Pero el shader encuentra su lista por el dword de
  datos de usuario, y **si el título no puso esa tabla el dword es 0**
  (`draw.rs:2673-2679`, «a shader reads one the title did not set, it
  reads 0»; `stage_lists` salta la tabla, `draw.rs:5019-5021`) y si la
  tabla es de otro heap es su desplazamiento (`draw.rs:2658-2659`). El
  shader lee entonces como lista lo que haya en ese sitio del trozo de
  memoria «scratch», que **no contiene solo listas**: lo comparten las
  constantes, los vértices generados y las tablas de trazado de rayos
  (`host.rs:11590-11615`; `draw.rs:1423`, `1562`, `1843`, `2211`, `6388`;
  `rt.rs:2855`, `3044`).
- Hoy ese caso acaba en la ranura nula por el `UMin` del handle
  (`shader.rs:703-709`) y en un desplazamiento acotado por el `UMin` de
  `shader.rs:487-496`. Sin ellos, un índice cualquiera: es la avería que
  `descriptor/host.rs:290-295` describe (fallo de página y dispositivo
  retirado en AMD, cuelgue en NVIDIA).
- Lo mismo las entradas que el programa elige con un índice que calcula:
  el host no escribe las que pasan de `LIST_MOST` (`draw.rs:5071-5072`).

Por eso se quedan: el `UMin` de cada handle del heap, el de los índices
que el programa calcula (`lower.rs` `heap_slot`), el de muestreadores
(2.047), `shifted` entero y el `UMin` final de cada acceso. Quitar los de
entradas fijas exige antes que el host dé una lista de ranuras nulas a
toda tabla de vistas que el título no puso, y una prueba de dispositivo
que lo ejerza: cambia el camino por draw de `draw.rs`, que aquí no se
puede ejecutar. Ganancia que queda ahí: 1 instrucción por descriptor y
bloque y hasta 3 por acceso de desplazamiento constante.

### P3, P6 y P7, uno por uno

| Patrón | Qué se hizo |
|---|---|
| P3, CBV raíz con desplazamiento constante (3 `icmp` + 3 `select`) | Ya lo plegaba la pasada `FOLD` (constantes): con desplazamiento constante no quedan. Con desplazamiento calculado hacen falta |
| `v_max/min_f32` | Con un operando constante distinto de cero, el arreglo de ±0 desaparece (`BITS`): es lógica entera con una sola respuesta, igual para toda entrada. Con constante 0 (el `max(x, 0)` corriente) el arreglo es necesario: el host puede dar cualquiera de los dos ceros |
| `v_med3_f32` | No entra. Con dos cotas constantes distintas de cero se demuestra igual a `min(max(x, lo), hi)` si `FMin`/`FMax` devuelven uno de sus operandos; pero el caso corriente es `clamp(x, 0, 1)`, y con una cota 0 el resultado depende de qué cero elige cada operación del host: no es demostrable. Para una fase con tolerancia declarada |
| `v_bfe_u32` / `v_bfe_i32` | Con desplazamiento y ancho constantes ya se plegaban; con registros, 9 → 7 y 16 → 13 por lo que `BITS` sabe de `and 31` |
| **`v_mul_legacy_f32`** (la más frecuente del título) | **No tiene forma más corta con los mismos bits**: `(a == 0 ∨ b == 0) ? +0 : a·b` no se deduce del producto (un desbordamiento por abajo da ±0 sin operando cero), y la prueba entera equivalente no da lo mismo en hosts que tratan los denormales como cero en la comparación. Lo que ya se hace: producto por sí mismo sin arreglo, factor constante con una comparación menos, comparaciones compartidas por la pasada `REUSE`. Quitar el arreglo cambia el resultado cuando un factor es 0 y el otro infinito o NaN (0 → NaN) y el signo del cero: es exactamente la clase de cambio del FMA. No entra sin tolerancia declarada y prueba de imagen |
| P7, cubos | No entra: la cara la elige el host al muestrear y no hay igualdad exacta que demostrar. Documentado para la fase con tolerancia. En los 11 pesados no aparece `v_cube*` entre las 60 instrucciones más frecuentes |

### Qué mide el usuario

Nada que configurar: sin `LARP_SHADER_OPT` va todo. El primer arranque
retraduce (una vez). Para A/B: `LARP_SHADER_OPT=127` es la traducción de
antes (otra retraducción, y otra al quitarla: la caché guarda cada ajuste
aparte). La línea a comparar es la de siempre (`times between presents
over the run`) y, con `LARP_CARD_TIMES`, los ms de `7115e46a79c78f98`,
`659fe9cae59dbd88` y `59b1ba494f18c894`, que son los que tienen f16.
**No se afirma ninguna ganancia en ms**: aquí solo se cuentan
instrucciones, y RADV puede ya simplificar parte.

### Siguiente paso, con lo que haría falta

Por orden de lo que la medida real dice que pesa:

1. **`v_mul_legacy` (≈ un cuarto del trabajo DXIL del título).** No hay
   atajo exacto. Dos caminos: (a) análisis de valores que pruebe que el
   otro factor es finito y que el signo del cero no se observa, shader a
   shader (grande; sin garantía de cubrir mucho); (b) tolerancia
   declarada por el usuario («0·∞ puede ser NaN») con prueba de imagen
   byte a byte en escenas reales y marcha atrás por `LARP_SHADER_*`.
   Necesita la decisión del usuario y capturas A/B en su tarjeta.
2. **f16 nativo (P8).** Tras esta fase una operación f16 son ~35
   instrucciones; con el tipo `half` de DXIL (16 bits nativos) serían 1-3,
   pero el redondeo y los denormales de cada host no están garantizados.
   Necesita una prueba de dispositivo por opcode f16 que compare con los
   bytes de consola en las dos tarjetas (`buffer_tests.rs` ya tiene la
   forma), y entonces es exacto donde la prueba pase.
3. **Tablas nativas (P1 de raíz) / la palabra de lista con el
   desplazamiento dentro.** Quita la lectura dependiente de
   `SLOT_SHIFTS` y el `UMin` (la ranura enmascarada a 21 bits ya está
   bajo el fin del heap de 2^21). Necesita: cambiar el formato de la
   palabra en `draw.rs`/`descriptor/host.rs` y el traductor a la vez, la
   lista nula para tablas sin poner (arriba), y pruebas de dispositivo en
   Windows. Es CPU por draw: medir con `LARP_FRAME_COSTS`.
4. **Memoria por punteros (P5) y SPIR-V directo**: solo en el camino
   Vulkan propio (`docs/vulkan.md`, etapas 1-3); `global_load_dword` son
   185 en los 11 pesados, casi todos en uno de cómputo (`6d7fe774…`).

### No se hizo, y por qué

- **Quitar comprobaciones por invariante del host**: el invariante tiene
  un agujero (arriba) y cerrarlo toca el camino por draw sin poder
  ejecutarlo aquí.
- **`v_med3`, cubos, `v_mul_legacy`**: no son idénticos bit a bit.
- **Ejecutar programas con imágenes o de ondas de 64 en `spirv_run`**: el
  arnés no enlaza imágenes y lavapipe no tiene ondas de 32/64.
- **GitHub Actions**: no se usa.

## Fase 16: por qué el trabajo de la tarjeta dura ~21-26 ms a media potencia (diagnóstico)

Encargo: explicar, con código y medida, por qué la cola gráfica tarda
21-26 ms por frame con la tarjeta a 85-116 W de 182, y decir qué cambio de
arquitectura lo quita. **No se tocó `crates/larp-shader/src` ni nada de lo
que se envía a la tarjeta: nadie retraduce y la imagen es la misma.**
Entran dos medidas (una con interruptor propio, apagada) y este texto. El
juego estuvo abierto toda la fase (solo lectura): **la causa no queda
demostrada; queda acotada, con el experimento que decide cada rama.**

### La medición de partida (PC de Linux, build `6b1eff3`, 7 dic 21:04-21:09 UTC)

RX 9060 XT 16 GB, RADV (Mesa 26.3.1-arch3.5, GFX12), vkd3d-proton de Proton
Experimental 11.0-20261112 (`build=2576c0b4adfae4a`), kernel
7.3.7-2-cachyos, FSR `quality` 1712x960→2560x1440, `LARP_CARD_TIMES=1`.
Sin ninguna variable `RADV_*`/`MESA_*`; `VKD3D_CONFIG=pipeline_library_app_cache`.

| Por frame | 21:04:30 | 21:08:59 |
|---|---|---|
| draws, tiempo entre presents | 7.726, 32,9 ms | 6.260, 27,5 ms |
| `graphics queue` (trabajo) | 25,73 ms en 1.606 clases | 20,81 ms en 1.473 |
| `between lists` (huecos) | 7,15 ms | 5,70 ms |
| `by class of work`: draws | 10,14 ms | 6,06 ms |
| dispatches | **12,75 ms** | **12,12 ms** |
| listas de la capa | 2,61 ms | 2,48 ms |
| comienzos de lista | 0,23 ms | 0,15 ms |

La tarjeta, 20 muestras a 0,25 s (21:09:05, 36-40 fps):

| Qué | Leído |
|---|---|
| `gpu_busy_percent` | media 70 (de 4 a 100: oscila muestra a muestra) |
| `mem_busy_percent` | media 15, máximo 30 |
| `power1_average` | 85-116 W, media 104 (`power1_cap` 182 W) |
| sclk (`freq1_input`) | 2.907-3.199 MHz en 19 de 20 (el nivel alto de `pp_dpm_sclk` es 2.780) |
| mclk, fclk | 1.258 MHz (el máximo) y 2.016 de 2.400, fijos |
| fdinfo del proceso, 1,01 s | `drm-engine-gfx` 85,5 % del tiempo, `drm-engine-compute` 2,6 % |
| enlace PCIe | la tarjeta negocia 32 GT/s x16 dentro de sí; **el enlace al puerto raíz (`0a:00.0`) va a 8,0 GT/s x16** (Gen3) |
| `amdgpu_pm_info` | no legible sin sudo |

### Lo que estos números ya dicen

1. **El suelo fijo son los dispatches.** 12,1-12,8 ms con 6.260 y con 7.726
   draws; los draws van de 6,1 a 10,1 ms con la escena. Con ~1.000 draws
   la cola daba 16,9 ms: 12 de dispatches + 2,5 de la capa + ~2 de draws.
   Eso es el techo de ~50 fps (más los huecos).
2. **La fase 15 no podía mover la cola.** Los tres programas de píxel más
   pesados suman 0,54 + 0,26 + 0,20 ≈ 1,0 ms de 20,8 (línea de las
   21:08:59): un 28 % menos de instrucciones en ellos es como mucho 0,3 ms,
   por debajo del ruido entre escenas. Que no se moviera **no** prueba que
   el tiempo no sea sombreado.
3. **Los dispatches son muchos programas, no uno.** Los 18 de cómputo que
   la línea nombra suman 5,67 ms (uno de 1,54; el resto 0,15-0,45), cada
   uno un tramo por frame; los otros 6,45 ms están en programas de menos
   de 0,15 ms cada uno: al menos 43 más. La línea no los nombraba (solo
   los cuarenta más pesados): entra la línea que sí (abajo).
4. **La tarjeta no está frenada por reloj ni por memoria propia.** sclk
   por encima de su nivel alto, mclk al máximo, `mem_busy_percent` 15 %.
   La cola tiene un trabajo en ejecución el 85 % del tiempo (fdinfo; la
   capa dice 89-91 %) y aun así consume el 57 % del tope. Cabe en dos
   explicaciones y solo en dos: o el trabajo ocupa pocos núcleos a la vez
   (pases cortos separados por esperas a que la tarjeta quede en reposo),
   o son pases limitados por otra cosa que el cálculo y la memoria de la
   tarjeta. La primera se mide contando esperas (abajo); la segunda con el
   A/B de resolución.

### Hipótesis, una por una

| Hipótesis | Estado | Evidencia |
|---|---|---|
| 1. Barreras, clears y copias que la capa graba alrededor de cada draw/dispatch | **sin decidir; es la candidata con mecanismo leído de punta a punta.** No se pudo contar con el juego abierto: entra el contador | Mecanismo (abajo, «La cadena de una barrera global»). La capa pasa los dispatches 1 a 1 (`draw.rs:4004`); el «clamp» por ejecución indirecta ya no existe salvo en dispatches partidos (`draw.rs:6628-6648`, `indirect.rs:1-34`). Las barreras de buffer del título van como **barreras globales** y las esperas propias de la capa y el «wait for earlier work» del título como globales ALL/COMMON→ALL/COMMON (`barriers.rs:6-16`, `414`, `934-936`, `1088-1094`; `list.rs:1992-2001`, `1156-1180`, `1438`, `1525-1534`) |
| 2. Fragmentación: pases de render rotos por lista o por estado | **sin decidir** (mismo contador). En esta tarjeta el coste no puede ser descompresión | Qué acaba un pase en vkd3d-proton `16ff748`, `libs/vkd3d/command.c`: `Barrier` (23056), `ResourceBarrier` (14073), `OMSetRenderTargets` con otros destinos (15458), todo dispatch (`update_compute_state`, 8340), `CopyResource` (11296), clears de un destino enlazado (15601-15644) y de UAV (16104-17042); lo suspenden `CopyBufferRegion` (9487), `CopyTextureRegion`, consultas con ámbito (17770), `ResolveQueryData` (17914), `WriteBufferImmediate` (20311). Un timestamp **no** lo acaba si su índice no se usó en la lista (17786-17797). En RADV sobre GFX12 una transición de profundidad no descomprime nada (`radv_cmd_buffer.c:16483-16484`: `if (pdev->info.gfx_level >= GFX12) return;`) y no hay DCC que desactivar por formato (`radv_image.c:153-154`). Acabar y abrir un pase no pide espera por sí mismo; la piden las barreras |
| 3a. Los dispatches leen el heap alimentado en memoria `GPU_UPLOAD` y eso penaliza | **descartada por código** | vkd3d-proton pide para `GPU_UPLOAD` memoria `DEVICE_LOCAL \| HOST_VISIBLE \| HOST_COHERENT` (`memory.c:805-807`): en RADV el tipo de VRAM visible (`radv_physical_device.c:548-551`, dominio `RADEON_DOMAIN_VRAM`). La tarjeta lee VRAM; lo que cruza el bus son las escrituras de la CPU |
| 3b. Lo que leen los shaders está en memoria del PC y cruza un enlace Gen3 | **descartada para lo que la capa controla; residual sin medir** | Desde el primer buffer `GPU_UPLOAD`, vkd3d-proton deja de poner los `UPLOAD` en VRAM (`memory.c:793-801`: «UPLOAD_HEAP memory will not use ReBar memory because the game has allocated memory from the GPU_UPLOAD_HEAP in the past»). Upstream ya lo sabía: el scratch de las listas (constantes de cada draw) y las tablas van a memoria de la tarjeta mapeada (`host.rs:3190-3222`, `descriptor/host.rs:489-498`). Lo que queda en `UPLOAD` son orígenes de copia (piezas, texturas, staging: `pieces.rs:592`, `texevents.rs:1288`, `staging.rs:232`), 730 MiB de GTT. La cola de copia (objetos y tomados, 26 MB por frame) sí lee del PC por el enlace Gen3: corre en el anillo de cómputo (`device.c:3138-3142`), 2,6 % ocupado |
| 3c. Buffers o texturas reservados (sparse) con coste de traducción | **descartada por código** | Solo son reservados los buffers de estructuras de trazado de rayos, su pool de posiciones y las piezas de geometría (`sparse.rs:1-12`, `295`); ninguna textura del título. Un buffer reservado se direcciona por las mismas tablas de páginas de la tarjeta que uno entero |
| 3d. ¿Pases a pantalla completa o por mosaico? | **sin decidir** | La línea nueva `direct compute dispatches a frame, by their groups` lo dice (grupos de cada dispatch) |
| 4. Formatos/flags que impiden compresión (DCC/HTILE) | **descartada para esta tarjeta** (GFX12), salvo HiZ | Los flags de las texturas del título son los del título (`resource.rs:1888`). En GFX12 no hay descompresión de profundidad ni de color en las transiciones (arriba). **Sí hay un caso propio de RDNA4**: RADV aplica por defecto el arreglo de HiZ «full» (`radv_physical_device.c:2831`), que apaga HiZ y da por inválidos sus metadatos en cuanto un draw escribe profundidad con profundidad y stencil activos a la vez (`radv_cmd_buffer.c:6219-6270`). Si el pase de geometría del título usa stencil, el descarte jerárquico de profundidad está apagado para él. Afecta a `draws` (6-10 ms), no a los dispatches. A/B abajo |
| 5. `auto` de amdgpu baja el reloj | **descartada como causa principal** | sclk 2.907-3.199 MHz, por encima del nivel alto de la tabla (2.780); mclk al máximo. En la muestra anterior (21:04) llegó a bajar a 2.355: el A/B con `high` puede valer algún punto porcentual, no los 12 ms |
| 6. La propia medida (`LARP_CARD_TIMES`) frena la tarjeta | **posible, sin medir; nuevo** | RADV: tras un timestamp de fin de tubería, la siguiente barrera con etapa de origen añade `AC_BARRIER_SYNC_BOTTOM_OF_PIPE` (`radv_query.c:2719-2725`, `radv_cmd_buffer.c:8000-8002`), un suceso que «espera a todo» (`ac_barrier.c:22-29`, `124-146`). Con un timestamp en cada cambio de pipeline (miles por frame), cada barrera del título pasa a esperar a toda la tubería. Además la lectura de los timestamps cuesta 0,52-0,53 ms de hueco por frame (ya medido). A/B abajo: es gratis |

### La cadena de una barrera global, leída entera

1. La capa: una entrada de buffer del título, y cada espera propia, es una
   barrera **global** (`barriers.rs:6-16`). `FULL` y las esperas de copia
   son `SYNC_ALL` con acceso `COMMON` antes (`barriers.rs:414`, `934`).
2. vkd3d-proton: `D3D12_BARRIER_ACCESS_COMMON` es
   `VK_ACCESS_2_MEMORY_WRITE_BIT | VK_ACCESS_2_MEMORY_READ_BIT`
   (`command.c:22546-22547`), y una barrera de buffer se trata como global
   (`command.c:22800-22808`: «We get very little out of buffer barriers»).
3. Mesa: `MEMORY_WRITE` se expande a todas las escrituras de las etapas
   (`src/vulkan/runtime/vk_synchronization.c:36-46`). En RADV, para una
   barrera sin imagen, `has_CB_meta = has_DB_meta = true` y la imagen no es
   «coherente» (`radv_cmd_buffer.c:8073-8074`): escritura de color →
   `SYNC_AND_INV_CB` + `INV_L2` (8109-8115), de profundidad →
   `SYNC_AND_INV_DB` (8117-8123), de transferencia → las dos (8125-8134),
   de almacenamiento → `INV_L2` (8087-8101).
4. `ac_barrier.c:124-146`: con CB y DB a la vez se emite
   `CACHE_FLUSH_AND_INV_TS_EVENT`: «Flush CB/DB. Note that this also idles
   all shaders, including compute shaders», más la invalidación de la
   caché L2.

Es decir: **cada barrera global ALL/COMMON de la capa es, en esta
tarjeta, vaciar la tubería entera, volcar e invalidar las cachés de color
y profundidad e invalidar L2**, aunque lo que ordena sea un buffer. Una
barrera de UAV entre dos dispatches del título, en cambio, es solo esperar
al cómputo e invalidar L2. Cuántas de cada una hay por frame es lo que no
se sabe: lo dice el contador. (Leído en Mesa `main`, `b3068ad7`,
27.0.0-devel, espejo `chaotic-cx/mesa-mirror`; el PC tiene 26.3.1: las
líneas pueden diferir, el camino no se comprobó en esa versión.)

### Qué entra

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| **El contador de pases del host, también en el build normal.** `passes.rs` (de upstream, hasta ahora solo en builds de diagnóstico) sustituye las entradas de la tabla de métodos de las listas del host por otras que cuentan y siguen, con las reglas de vkd3d-proton: draws y pases abiertos, pases por número de draws, qué llamada acabó cada pase (barreras del título, sus esperas 0x420, esperas de la capa, dispatches, cambio de destinos, clears), qué los suspendió (copias, consultas), grupos de cada dispatch directo, envíos por cola. Añadido: llamadas totales de cada clase que suspende, clears de color y de profundidad, y las entradas de las llamadas `Barrier` (globales o de buffer, **cuántas con acceso COMMON antes**, de textura, cuántas cambian de layout). Las líneas salen a nivel `info` detrás de las de `LARP_CARD_TIMES` | `LARP_HOST_PASSES=1` junto a `LARP_CARD_TIMES` (**apagado**; en builds de diagnóstico, como antes) | `tools/check-windows.sh` con y sin `--features diagnostics`, sin avisos nuevos. **No ejecutado en ningún dispositivo** (el juego estaba abierto) | «Los A/B», punto 1 |
| `the card's time by class of work` dice además, por clase, tramos por frame, número de clases y cuánto de su tiempo está en clases cuyo tramo medio no llega a 0,05 ms | `LARP_CARD_TIMES` | compila; `cardzones::tests` no cambia | Si los dispatches son pocos tramos largos o muchos cortos |
| Línea nueva `the card's time in dispatches by program (LARP_CARD_TIMES) ...: the heaviest sixty of N as ms a frame (stretches a frame)` | `LARP_CARD_TIMES` | compila | La lista de programas de cómputo para `shader_cost` (fase 14) |

Sin `LARP_HOST_PASSES` nada cambia en lo que la capa llama: `on()` es
falso, la tabla de métodos no se toca. Con ella cuesta un cerrojo por
llamada contada en los hilos que graban (procesador, no tarjeta): los
tiempos de `frame costs` de esa sesión no se comparan con los de otra.

Qué se buscó antes de escribir: el contador ya existía (`passes.rs`,
upstream) y no hay ninguna medida suya en `docs/`; RGP (abajo) da lo mismo
y más, pero necesita instalar la herramienta de AMD y abrir la captura a
mano.

### Los A/B, por orden de valor (todos son una línea en `~/.config/larp/linux.env` y relanzar)

`linux.env` se carga con `set -a` (`linux/common.sh:62-67`): cualquier
variable llega al proceso. Comprobar siempre con
`tr '\0' '\n' < /proc/$(pgrep -f 'larp[.]exe run' | head -1)/environ | grep -E 'RADV|MESA|radv_|LARP_HOST|LARP_UPSCALER'`.
Misma escena (parado en el mismo sitio, dos minutos), una variable cada
vez, y de cada sesión las líneas `host: N fps`, `the card's time by class
of work`, `the card's time by what ran` y, con el punto 1, las de `render
passes`.

1. **`LARP_HOST_PASSES="1"`** (build de esta fase). Decide las hipótesis 1,
   2 y 3d. Mirar: `passes ended a frame` (cuántas barreras del título,
   cuántas esperas 0x420, cuántas esperas de la capa), `entries of the
   Barrier calls ... N global or buffer (M of them with any access
   before)`, `direct compute dispatches a frame, by their groups`, y en `by
   class of work` los tramos de dispatches. Si M son cientos o miles por
   frame, la cadena de arriba es la causa candidata con número.
2. **Resolución: `LARP_UPSCALER_SCALE="performance"`** contra `quality`
   (1280x720 frente a 1712x960: 44 % menos píxeles; el arranque dice
   `max_render=`). Mirar `dispatches X ms` y `draws X ms`. Si los
   dispatches bajan cerca de ese 44 %, es sombreado/memoria por píxel y el
   camino es la traducción de los programas de cómputo (la línea de los
   sesenta dice cuáles) o la resolución; si bajan menos de un 15 %, es
   coste fijo por pase: esperas y vaciados. Indicio que ya hay, débil
   (builds y escenas distintas): con `balanced` la cola daba 18,0 ms a
   3.788 draws y 28,6 a 8.618 (fase 12); con `quality`, 18,9 a 2.924 y
   24,8 a 7.144 (fase 13): un 29 % más de píxeles no se ve.
3. **`LARP_CARD_TIMES` quitada** (comentar la línea): solo `host: N fps` y
   `times between presents`. Si los fps suben más de un 5 % en el mismo
   sitio, la medida frena la tarjeta (hipótesis 6) y los milisegundos de
   todas las fases están inflados en esa proporción.
4. **`RADV_DEBUG="syncshaders"`** y después **`RADV_DEBUG="fullsync"`**
   (Mesa, `docs/envvars.rst`: «synchronize all pending work after all
   draws/dispatches (this includes syncshaders but also flushes all
   caches)»; `radv_cmd_buffer.c:2207-2240`). Es la prueba inversa: fuerza
   tras **cada** draw y dispatch lo que una barrera global hace.
   `syncshaders` − normal = lo que hoy se gana por solapar trabajo;
   (`fullsync` − `syncshaders`) / (draws + dispatches por frame) = lo que
   cuesta un vaciado de cachés. Ese coste por el M del punto 1 es lo que
   hoy cuestan las barreras globales. Si con `syncshaders` los dispatches
   no cambian, ya corren en serie.
5. **RDNA4: `radv_gfx12_hiz_wa="disabled"`** (opción de driconf; Mesa la
   lee del entorno, `src/util/xmlconfig.c:431-443`). Solo para medir: es
   un arreglo de un fallo del hardware y puede dejar artefactos de
   profundidad. Mirar `draws X ms`. La inversa, `RADV_DEBUG="nohiz"`: si
   con ella `draws` no cambia, HiZ ya estaba apagado por el arreglo.
6. **Una captura RGP**: `MESA_VK_TRACE="rgp"` y
   `MESA_VK_TRACE_TRIGGER="/tmp/larp-rgp"`, y con el juego en la escena
   `touch /tmp/larp-rgp`; la captura queda en `/tmp/*.rgp` y se abre con
   Radeon GPU Profiler (Radeon Developer Tool Suite, hay build de Linux).
   Da por suceso su duración, cada barrera con lo que vacía (los
   `AC_RGP_FLUSH_*` de `ac_barrier.c`) y la ocupación de ondas: es la
   medida directa de «ocupada sin trabajar». Con
   `VKD3D_CONFIG="pipeline_library_app_cache,debug_utils"` vkd3d-proton
   etiqueta cada barrera («Global barrier (...)», `command.c:22739-22747`).
7. **`power_dpm_force_performance_level`** (no se ejecutó; necesita root):
   `echo high | sudo tee /sys/class/drm/card1/device/power_dpm_force_performance_level`,
   jugar, y `echo auto | sudo tee ...` al acabar. Mirar `host: N fps` y
   `freq1_input`. Se espera poco (hipótesis 5).
8. **`LARP_RADV_TRANSFER_QUEUE="1"`** (fase 13, punto 4): sigue pendiente;
   toca los huecos (1-1,9 ms tras la cola de copia), no el trabajo.

### La causa más probable, y qué la quita

Sin el contador no se puede poner número. Con lo leído, el orden es:

1. **Esperas y vaciados entre pases cortos** (hipótesis 1 con 6): explica a
   la vez los dispatches en decenas de programas de 0,1-0,4 ms, el
   consumo a media potencia con la cola ocupada y `mem_busy` al 15 %. Si
   el punto 1 lo confirma, el arreglo es de la capa y pequeño frente a lo
   demás: que las barreras globales que solo ordenan buffers no nombren
   escrituras de color, profundidad ni transferencia (acceso explícito de
   buffer en vez de COMMON en `barriers.rs`, con interruptor), y unir las
   esperas contiguas. Coste: días, con prueba de dispositivo; riesgo: una
   espera del título (0x420) que sí ordenara una textura. Ganancia: no se
   puede decir sin los puntos 1 y 4; el techo son los 12 ms de dispatches
   más parte de los draws.
2. **Trabajo real por píxel de los programas de cómputo traducidos**: si
   el punto 2 lo confirma, no hay nada que quitar del flujo de órdenes; es
   la fase 14/15 aplicada a cómputo (ahora con la lista de programas) o el
   camino Vulkan propio (`docs/vulkan.md`).
3. **HiZ apagado en RDNA4** para los draws: hasta parte de 6-10 ms, solo
   en esta tarjeta; lo decide el punto 5 y no es de la capa.

El dato de Windows (RTX 5070 Ti, ~20 fps en una fase anterior) no se pudo
volver a medir: esa sesión es anterior a las fases 11-13, cuando mandaba
el procesador; no dice nada de esta cola.

### No se hizo, y por qué

- **Cambiar las barreras de la capa**: la causa no está demostrada; el
  encargo pide medida antes. El contador es el paso previo.
- **Ejecutar algo en el PC de Linux**: el juego estuvo abierto; ni build
  ni pruebas de dispositivo. `LARP_HOST_PASSES` no se ha ejecutado en un
  build normal en ningún sitio (en builds de diagnóstico es el código de
  upstream).
- **`amdgpu_pm_info`, `perf`/GPUVis de la cola**: piden root.
- **Leer Mesa 26.3.1**: se leyó `main`; `gitlab.freedesktop.org` no es
  alcanzable desde aquí.
- **Windows**: sin sesión en esta fase.

## Fase 17: qué hay detrás del recuento de pases y barreras, y una partida que se mide sola

Encargo: con el recuento de la fase 16 ya medido (RX 9060 XT, RADV GFX12,
build `8cea830`, `LARP_CARD_TIMES=1 LARP_HOST_PASSES=1`, 11.320 draws,
40,7 ms por frame), decir de quién es cada número, qué parte es artefacto
de medir y qué se puede quitar. Requisito añadido a mitad de fase: **el
usuario no vuelve a abrir y cerrar el juego para cada A/B**; las medidas
salen de una partida normal. **No se tocó `crates/larp-shader/src`: nadie
retraduce. Con todo apagado (por defecto) la capa envía lo mismo que
antes.**

### Las cinco preguntas

**1. Qué altera `LARP_CARD_TIMES` (y `LARP_HOST_PASSES`).**

- `LARP_CARD_TIMES` **no cambia colas ni añade esperas de CPU**. La frase
  «in a timing run, where every submission runs on the graphics queue and
  is waited for» de la línea de envíos habla de `LARP_GPU_TIMING`
  (`host.rs:4017`, `4116`), otra variable; la línea ahora la nombra.
- Lo que sí añade a cada lista del host (`cardzones.rs`):
  - un `EndQuery(TIMESTAMP)` en cada marca (`marked`, `cardzones.rs:314`):
    con las sumas, una por cada cambio de pipeline entre draws
    (`draw.rs:3000`, `draws_by_pipeline`) y por cada cambio de programa de
    cómputo, más el inicio de la lista y su cierre (`close_on`, `:344`).
    Con los números medidos: 3.534 + 1.972 tramos de draws y dispatches =
    5.506 marcas, más inicios y cierres de 218 listas y los de las listas
    de la capa. **Las 6.206 llamadas «BeginQuery / EndQuery» son, casi
    todas, estas**: al título le quedan como mucho unas 700 (la línea
    nueva lo dice exacto, por tipo);
  - un `ResolveQueryData` por lista al cerrar, y dos en uno de cada ocho
    cierres (`PROBE_EVERY`): son la mayoría de las 258 medidas.
- Qué hace vkd3d-proton (`16ff748`, `command.c`) con ellas: un timestamp
  cuyo índice la lista no usó **no acaba ni suspende el pase**
  (`d3d12_command_list_EndQuery`, 17786-17797, con
  `d3d12_command_list_reset_query`, 7075-7086); es `vkCmdWriteTimestamp2`
  con `ALL_COMMANDS` dentro del pase. El `ResolveQueryData` de timestamps
  sí lo suspende y es `vkCmdCopyQueryPoolResults` con
  `VK_QUERY_RESULT_WAIT_BIT` (17911-17921).
- Qué hace RADV (Mesa `b3068ad7`) con cada una:
  - el timestamp es un suceso de fin de tubería (`radv_query.c:2671-2674`)
    precedido de `radv_emit_cache_flush` (2710), y deja
    `pending_timestamp_flush_bits = SYNC_BOTTOM_OF_PIPE` (2719-2725): la
    siguiente barrera con etapa de origen lo suma
    (`radv_cmd_buffer.c:8000-8002`), y con él la barrera deja de ser un
    `CS_PARTIAL_FLUSH`/`PS_PARTIAL_FLUSH` y pasa a esperar a todo
    (`ac_barrier.c:22-29`, `124-146`: «TS events wait for everything»);
  - la copia de resultados con `WAIT` añade la misma espera
    (`radv_query.c:1701-1702`) y es **un dispatch de cómputo propio del
    driver** (`radv_query_shader`, 1661-1716, `radv_unaligned_dispatch`),
    con su guardar y reponer estado: unas 250 por frame.
- Cuánto de los 31 ms es artefacto: **no se puede decir leyendo código**.
  Lo medido es solo la lectura de vuelta (0,52 ms de hueco por frame,
  fase 13). El resto (cada barrera convertida en espera total, ~6.000
  sucesos de fin de tubería) se mide ahora dentro de una partida:
  `LARP_CARD_TIMES_PAUSE` en el ciclo (abajo).
- `LARP_HOST_PASSES` no añade ninguna llamada a ninguna lista: cuenta en
  la tabla de métodos (un cerrojo por llamada en los hilos que graban).
  Desde esta fase funciona **sin** `LARP_CARD_TIMES`: es el recuento
  ligero.

**2. Las queries y los «3.461 pases reanudados».** **Son nuestras, y los
pases reanudados eran un error del contador, no de la tarjeta.**
`passes.rs` contaba todo `BeginQuery`/`EndQuery` como suspensión; vkd3d-proton
no suspende por:
- timestamps (arriba);
- oclusión: el heap de oclusión es de los «inline»
  (`vkd3d_private.h:1942-1946`): `BeginQuery` solo apunta la query
  (`d3d12_command_list_enable_query`, `command.c:5066-5090`; acaba el pase
  solo si hay una resolución pendiente de ese índice, 17717-17722) y
  `EndQuery` la cierra dentro del pase (`d3d12_command_list_disable_query`,
  5092-5118). La capa traduce la oclusión del título a queries de oclusión
  del host por segmentos (`query.rs:1-11`, `:290`, `:326`), en un heap de
  ese tipo (`:384`): no parte pases.

Solo las estadísticas de pipeline (heap no «inline», tipo con ámbito)
acaban y reabren el pase (17728-17747, 17773-17784); la capa no las ejecuta
(`list.rs:1902-1905`). Lo que de verdad suspende pases en el recuento
medido son las copias (`CopyBufferRegion` 172, `CopyTextureRegion` 135
llamadas por frame, no todas con pase abierto) y las 71 construcciones de
estructuras. **No hay nada que arreglar en las queries del título**; el
contador queda corregido y dice las llamadas por tipo.

**3. Los 3.413 dispatches.** Los del título pasan uno a uno
(`draw.rs:3996-4004`; indirectos `draw.rs:6712-6724`); la capa no los
parte salvo los que piden más de 65.535 grupos (`indirect::PART`). Los
propios de la capa: comparación y hash de copias en tarjeta por piezas de
64 KiB (`host.rs:8191`, `8326`, `8358`: `Dispatch(piezas, 1, 1)`),
geometría de trazado de rayos (`rt.rs:2331`, `2984`, `3002`, `3072`,
`3607`), el clamp de registros partidos (`indirect.rs:739`), el desmosaico
(`carddetile.rs:294`) y los de postproceso (`sharpen.rs`, `mvfg.rs`,
FSR). Todos los de la capa son `N x 1 x 1` salvo desmosaico y postproceso:
**parte de los 735 de 1x1x1 y de los 2/3/4/5/8x1x1 puede ser de la capa**
(comparaciones de una o pocas piezas); el recuento medido no los separa de
los del título y esta fase no pudo medirlo (el juego no se relanza a
petición). La clase «dispatches» de `LARP_CARD_TIMES` (15,4 ms, 870
programas) es solo del título: lo de la capa va en «listas de la capa»
(3,06 ms). Unir dispatches del título no es posible sin cambiar lo que
calculan (cada uno lleva sus constantes y sus vistas). Y **un dispatch no
lleva vaciado por sí mismo**: RADV acumula los bits de las barreras y los
emite antes del siguiente draw o dispatch (`radv_cmd_buffer.c:16993`,
`14845`), así que entre dos dispatches sin barrera del título en medio no
hay espera. Los puntos de espera por frame son como mucho las llamadas
`Barrier` (846 grupos del título) más las nuestras, no 3.413.

**4. Las 1.741 entradas globales o de buffer.**
- De dónde salen: cada entrada de buffer de un grupo del título es una
  barrera global con sus cuatro valores (`barriers.rs:6-16`, `read`), las
  entradas de textura de profundidad con gemela añaden otra
  (`Read::texture`), y las propias son las esperas de copia y de clamp
  (`Wait::global`) y el 0x420 (`sync_wait`). Solo 71 llevan acceso COMMON.
- Cómo llegan: vkd3d-proton traduce etapa y acceso
  (`command.c:22426-22605`), añade etapas a los accesos
  (`vk_sanitize_stage_flags_for_access`) y **une todas las entradas de una
  llamada en una sola barrera de memoria** (`22796`,
  `d3d12_command_list_barrier_batch_add_global_transition`, 13699).
- Qué hace RADV GFX12 con cada combinación, para una barrera sin imagen
  (`radv_cmd_buffer.c:7975-8025`, `8062-8136`; `ac_barrier.c`):

  | Antes de la barrera | Lo que emite |
  |---|---|
  | etapa de cómputo, acceso UNORDERED_ACCESS | `CS_PARTIAL_FLUSH` + vaciar e invalidar L2 |
  | etapas de sombreado gráfico, UNORDERED_ACCESS | `PS_PARTIAL_FLUSH` (y VS) + L2 |
  | COPY (`COPY_DEST`) | suceso de fin de tubería que vacía CB y DB y espera a todo, + L2 |
  | COMMON (cualquier acceso) | lo mismo: `MEMORY_WRITE` son todas las escrituras |
  | solo lecturas (SHADER_RESOURCE, COPY_SOURCE...) | ningún vaciado de caché, **pero sí la espera de etapa** (`radv_stage_flush`): `CS`/`PS`/`VS_PARTIAL_FLUSH` según SyncBefore; con COPY, las dos |
  | cualquiera, tras un timestamp de `LARP_CARD_TIMES` | además espera a todo (pregunta 1) |

- Qué es redundante: repetidas seguidas, **nada que ganar** (RADV ya las
  funde, y vkd3d-proton dentro de una llamada). Las entradas entre dos
  lecturas sí: no ordenan ningún dato y aun así esperan a la etapa
  nombrada. Es lo que entra con interruptor (abajo). Cuántas son por frame
  no se sabe: la línea del ciclo lo dice.
- Lo que **no** es seguro y no se hizo: quitar la espera de una entrada
  lectura→escritura (la escritura posterior no debe adelantar a la
  lectura anterior); estrechar el acceso de las que el título declara con
  escritura; seguir «escrito desde la última barrera» por recurso (un
  buffer del título no tiene un recurso del host que lo represente,
  `barriers.rs:10-15`, y los shaders eligen vistas del heap por índice,
  que la capa no ve).

**5. Las 1.901 transiciones de layout.** Las pide el título casi todas:
la capa no cambia el layout de una textura del título para un uso que
refleja una orden suya (`barriers.rs:28-31`). Lo que añade la capa: las
copias gemela↔profundidad en las entradas que entran o salen de
UNORDERED_ACCESS (`Read::twins`), los corchetes de sus propias listas en
el envío (`bracket`), las transiciones de FSR (`fsr.rs:414`, `460`) y sus
`ResourceBarrier` (111 por frame, 46 de UAV). En RADV GFX12 una transición
no descomprime nada (fase 16) y una imagen es coherente con L2
(`radv_image.c:928-929`): lo que cuesta es la espera de su etapa y acceso
de origen, como en la tabla. Si hay idas y vueltas evitables no se podía
saber con el recuento anterior: la línea nueva cuenta las entradas de
textura del título, las de la capa y las que devuelven una textura al
layout del que otra entrada de la misma lista la sacó sin nada grabado
entre las dos.

### Qué entra

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| **Ciclo A/B dentro de una partida** (`abcycle.rs`). La partida se corta en tramos de N segundos: uno de cada dos va como dicen las variables y, entre ellos, uno con un interruptor al revés, por turno. Se descartan los 30 primeros frames de cada tramo. Una línea por tramo (`A/B cycle (LARP_AB_CYCLE), stretch N`): qué estaba activo, frames, mediana y percentil 95 entre presents, y por frame draws, dispatches, entradas de buffer del título que ordenan algo, las que están entre dos lecturas (de cada clase), las pasadas al host, llamadas de barrera con algo que pasar y grabadas; con `LARP_HOST_PASSES`, pases abiertos y reanudados. Tras cada vuelta, una línea por interruptor (`A/B cycle so far`): diferencia media de su tramo contra los dos tramos base de antes y después, en ms y en %, pares usados y pares descartados por escena distinta (draws a más de un 15 %). No hay «fin de sesión» fiable en la capa: las últimas líneas `so far` del log son el resultado, como `times between presents over the run` | `LARP_AB_CYCLE=<segundos>` (**apagado**; mínimo 5) | `tools/check-windows.sh` con y sin diagnósticos, clippy sin avisos; pruebas `abcycle::tests` (turnos, emparejado, lectura de la variable): ver «Pruebas» | Todo: es el instrumento |
| **Entradas de buffer del título entre dos lecturas, no pasadas** (`barriers.rs`, `Global::between_reads`, `Read::trim`): acceso antes y después solo de lectura, sin COMMON ni NO_ACCESS, y que no ordene execute-indirect (vkd3d-proton solo lee los argumentos en el orden de la lista a partir de una barrera así, `d3d12_barrier_invalidates_indirect_arguments`, `command.c:22387`, `22763-22769`: esas se quedan). Una llamada que se queda sin entradas no se graba y no acaba pase. Las esperas propias y el 0x420 no se tocan. Dos interruptores, leídos al grabar cada llamada (un atómico): las que nombran un trabajo concreto antes, y las que nombran todo (SyncBefore ALL) | `LARP_BARRIER_SKIP_READS`, `LARP_BARRIER_SKIP_READS_ALL` (**apagados**) | prueba `barriers::tests` (qué se salta y qué no, incluidas las esperas de la capa): ver «Pruebas». **Nunca ejecutado con el título** | El ciclo: cuántas hay por frame y qué mueve quitarlas |
| **`LARP_CARD_TIMES` pausable**: con el interruptor encendido las listas no toman timestamps ni los leen | `LARP_CARD_TIMES_PAUSE` (**apagado**; el ciclo lo alterna solo si hay `LARP_CARD_TIMES`) | compila | Cuánto frena medir (pregunta 1). Con el ciclo, las sumas de `LARP_CARD_TIMES` salen bajas: reparten lo medido entre todos los frames |
| **Recuento ligero**: `LARP_HOST_PASSES` sin `LARP_CARD_TIMES`; sus líneas siguen a la línea de frames | `LARP_HOST_PASSES=1` | compila | — |
| **El contador de pases, corregido**: un timestamp o una query de oclusión no suspende; línea nueva con las llamadas de query por tipo, las entradas de textura del título y de la capa, y las idas y vueltas | `LARP_HOST_PASSES` | compila; reglas citadas arriba | «begun again after a suspension» real |

### Lo que el usuario hace (una vez)

En `~/.config/larp/linux.env`, y jugar una partida normal:

```
LARP_AB_CYCLE="20"
LARP_HOST_PASSES="1"
```

Sin `LARP_CARD_TIMES` la partida no lleva timestamps: es la medida
limpia de los dos interruptores de barreras. Con dos interruptores una
vuelta son 80 s; diez minutos de juego dan 7 pares por interruptor. Para
medir además el coste de `LARP_CARD_TIMES`, otra partida con
`LARP_CARD_TIMES="1"` añadida (el ciclo incluye entonces
`LARP_CARD_TIMES_PAUSE`). Mirar al final del log:

```
grep 'A/B cycle so far' larp.log | tail -3
```

y en cualquier línea `stretch`: `between two reads naming the work before
them` y `naming all work`. Si las dos son ~0, el título no hace barreras
entre lecturas y los interruptores no pueden mover nada.

Ganancia esperada, sin adornos: **desconocida, y puede ser cero.** Solo
quita esperas de etapa de barreras que no ordenan datos; si son decenas
por frame no se verá. No se promete ningún fps.

### Capturar un frame y reproducirlo sin el juego: evaluado, no hecho

- Lo que hay en upstream: el volcado de operaciones (`capture.rs`, texto,
  solo diagnósticos) y el grabador de pases (`passrec.rs`: texturas y
  constantes de programas elegidos). Ninguno guarda lo necesario para
  volver a ejecutar un frame.
- Lo que haría falta en la capa: interceptar todas las llamadas de las
  listas del host (la tabla de métodos, como `passes.rs`) y serializarlas
  con sus argumentos; y además el estado del que dependen: cada recurso
  del host (descripción, heap, contenido de los buffers y texturas que el
  frame lee: gigabytes), los heaps de descriptores, firmas raíz,
  pipelines con su DXIL, estructuras de aceleración, y los envíos con sus
  vallas entre las tres colas. Y un reproductor que lo recree. Semanas, y
  solo mediría interruptores que actúan por debajo de la captura; los de
  esta fase actúan al grabar, por encima.
- Lo que existe fuera y habría que probar antes de escribir nada
  (**no comprobado en esta fase**, no hay red hacia sus repositorios ni
  se puede ejecutar el juego): una captura a nivel Vulkan del proceso bajo
  Proton (GFXReconstruct de LunarG, o RenderDoc) reproducida en bucle
  mediría el coste en tarjeta de un frame fijo con cada opción de RADV
  (`RADV_DEBUG`, HiZ), pero no los interruptores de la capa: para esos
  haría falta una captura por estado, es decir, otra partida. El ciclo A/B
  responde lo mismo con una sola.

### Pruebas

`tools/check-windows.sh` (workspace y pruebas), `tools/check-windows.sh
check -p larp-gpu --features diagnostics --tests` y `clippy -p larp-gpu`:
sin avisos nuevos. `cargo test -p larp-shader -p larp-formats -p
larp-core`: pasa.

En el PC de Linux (RX 9060 XT, Proton Experimental con `umu-run`, clon y
`CARGO_TARGET_DIR` aparte, commit `35c7465`, juego cerrado):

- `cargo xwin test -p larp-gpu --lib --no-run --target
  x86_64-pc-windows-msvc`, y `t.exe abcycle:: barriers::tests
  cardzones::tests`: `6 passed; 0 failed` (las tres de `abcycle`, la de
  `barriers`, las dos de `cardzones`).
- `t.exe --ignored --test-threads=1 wait32_mask_on_guest_queues` en la
  tarjeta, sin variables `LARP_*`: `1 passed`. Dice que el build con todo
  apagado sigue enviando y esperando listas; **no** ejercita las barreras
  del título (no hay prueba de dispositivo que las grabe sin el juego).

### No se hizo, y por qué

- **Encender nada por defecto**: ningún interruptor se ha ejecutado con el
  título.
- **Separar los dispatches de la capa de los del título en el recuento**:
  pide marcar cada sitio; el ciclo ya da dispatches por frame y la clase
  «listas de la capa» su tiempo.
- **Quitar el COPY que la capa añade al salir de un layout de lectura**
  (`barriers.rs`, `side`): en RADV hace que la espera sea de PS y CS a la
  vez, pero ordena las copias propias de la capa (generación de frames,
  vistas con otro formato) que no llevan barrera; no es demostrablemente
  seguro.
- **Pasar a vkd3d-proton los pares de acceso que D3D12 rechaza** en vez
  de COMMON (`Read::host_access`): son parte de 71 entradas por frame, y
  en Windows la lista no cierra.
- **Conmutar en caliente `LARP_HEAP_FEED_DIRECT` / `LARP_UPLOADS_DIRECT`**:
  deciden dónde se crean recursos; no son conmutables.
- **Leer Mesa 26.3.1**: se leyó `main` (`b3068ad7`), como en la fase 16.
