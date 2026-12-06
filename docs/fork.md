# Qué cambia este fork

Lo que este fork añade sobre `gamingwithhomie/larp`, fase por fase: qué hace
cada cambio, con qué interruptor se apaga para comparar, cómo se comprobó sin
el juego y qué queda por medir con el juego. Cada fase añade su sección al
terminar; lo que no esté aquí no está hecho.

Regla de lectura: «comprobado» dice qué prueba lo ejercita y dónde corre.
Ningún cambio de rendimiento se ha medido con el título, porque aquí no se
puede ejecutar; la columna «por medir» dice qué línea del log comparar entre
dos ejecuciones de la misma escena, con el interruptor en cada posición.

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

## Fase 0: banco de pruebas y medición

| Cambio | Interruptor | Comprobado | Por medir con el juego |
|---|---|---|---|
| Decodificador de shaders contrastado con LLVM (8.294 candidatos, 146 diferencias aceptadas y anotadas en `crates/larp-shader/tests/llvm_oracle/known.txt`) | ninguno, es una prueba | Linux, en cada push | nada |
| `v_fma_legacy_f32` y `v_fmac_legacy_f32` se traducen fusionadas, como las nombra LLVM para `gfx1030` (antes: producto y suma por separado) | `LARP_FMA_LEGACY=0` vuelve a lo anterior | la prueba contra LLVM (nombres); el resultado numérico no tiene prueba | diferencias de imagen entre las dos posiciones. Cambia la clave de la caché: los shaders se traducen de nuevo en el primer arranque |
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
host device» de `.github/workflows/build.yml`, que las ejecuta de una en
una. Si traduce shaders necesita `crate::shader_replace::open()` (con
`LARP_SHADER_REPLACE=0` en el entorno). `larp_core::logging::init()` hace
que los avisos de la capa salgan en la salida de la prueba. Una prueba que
fija estado global del proceso (la carpeta de la caché de pipelines) va en
un paso propio. Un push que solo cambia `docs/` o `*.md` no ejecuta nada en
GitHub.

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
