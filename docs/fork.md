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
- Las pruebas de `larp-gpu` que necesitan dispositivo siguen marcadas
  `#[ignore]` y no corren en GitHub: su dispositivo (`crate::host::host()`)
  no carga `LARP_WARP_DLL`; solo lo hacen las de `larp-shader`. No se sabe
  qué shader model da el adaptador propio de Windows Server 2025.
- Título sintético completo: la capa ya se puede manejar sin el juego desde
  sus pruebas (`crate::host::host()`, `crates/larp-gpu/src/list/wait_tests.rs`),
  así que cada fase escribe los escenarios del subsistema que toca en vez de
  un ejecutable falso aparte.
