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

Las dos líneas que resumen una ejecución (la última de cada tipo es la de
toda la ejecución):

- `times between presents over the run: ...`: frames, mediana, percentiles
  99 y 99,9, el más largo, y cuántos frames tardaron 50 ms y 100 ms o más.
- `hitch: a frame began after ... this run: N hitches, S s, by longest
  wait: ...`: cada frame que tardó `LARP_HITCH_MS` (500 ms) o más y qué
  esperaba la capa. Las líneas `hitch:` anteriores nombran cada hilo y su
  espera.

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
