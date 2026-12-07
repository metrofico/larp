# Reglas de trabajo en este fork

## 1. No reinventar la rueda

Antes de construir una pieza, buscar si ya existe una que se pueda enchufar
(SDK, herramienta, crate, proyecto de referencia). Solo se escribe algo propio
cuando no existe, no se puede integrar por licencia o técnica, o se midió que
no sirve. La propuesta debe decir qué se buscó y por qué no alcanza.

Si la pieza no existe y podemos construirla, se construye. Si existe una
referencia que ayude (código abierto, especificación, paper), se estudia y se
parte de ella para superarla, respetando su licencia.

Preguntas que hay que hacerse antes de escribir cada pieza, y responder con
hechos, no de memoria:

- ¿Y si usamos esto que ya existe? ¿Es técnicamente mejor que lo que haríamos?
- ¿Qué hace la referencia mejor que nosotros, y qué podemos hacer mejor que ella?
- ¿Cómo se mide que la elección fue la correcta?

Ya comprobado:

- Ensamblar y desensamblar shaders de consola (GFX10 / RDNA2):
  `llvm-mc -triple=amdgcn -mcpu=gfx1030 -show-encoding` y
  `llvm-objdump -d --mcpu=gfx1030`. No escribir un ensamblador propio.
- Escalado y generación de frames: DLSS, FSR y Streamline se integran como
  están (`crates/larp-gpu/src/dlss.rs`, `fsr.rs`, `slfg.rs`).
- Perfilado: Tracy (`crates/larp-tracy`), con el feature `tracy`.

## 2. Lo que no se mide no se mejora

Ningún cambio de rendimiento o de imagen se da por bueno sin medición antes y
después, con la misma escena y la misma máquina. Cada optimización:

- entra con un interruptor `LARP_*` para comparar A/B sin recompilar, como en
  `crates/larp-gpu/src/perf_flags.rs`;
- declara qué métrica mueve y cuánto se espera;
- deja el número medido en el mensaje del commit o en el comentario del código,
  como ya hace el resto del proyecto.

Medición que ya existe: percentiles de tiempo entre presents en el log
(`crates/larp-gpu/src/host.rs`, `intervals_line`), zonas de Tracy, y el aviso
de bloqueos (`crates/larp-gpu/src/stall.rs`).

No afirmar nada de memoria sobre drivers, extensiones o SDKs: citar el código
del repo o una fuente primaria, y decir qué quedó sin comprobar.

## 3. Cuándo se ejecutan las pruebas

No se ejecuta la batería de pruebas tras cada cambio pequeño. Se ejecuta al
terminar un conjunto grande de funcionalidad; ahí se itera y se corrige hasta
que pase. Mientras se escribe basta con que compile.

## 4. Calidad del código

Prohibido:

- fugas de memoria o de recursos (memoria, handles, objetos de GPU, hilos):
  todo lo que se adquiere tiene dueño y se libera;
- código que no sea relevante para la tarea: sin funciones sin uso, sin
  abstracciones para casos hipotéticos, sin restos de depuración.

## Qué se puede ejecutar dónde

- En Linux compilan y pasan las pruebas de los crates puros:
  `cargo test -p larp-shader -p larp-formats -p larp-core`.
- El decodificador de shaders contra LLVM (necesita `llvm-mc` y
  `llvm-objdump` de LLVM 18 en el PATH):
  `cargo test -p larp-shader --test llvm_oracle -- --ignored`.
  Las diferencias aceptadas están en
  `crates/larp-shader/tests/llvm_oracle/known.txt`.
- El DXIL que escribimos, por el conversor que lo lee en Linux bajo Proton
  (necesita `dxil-spirv`, que no está empaquetado: se construye fuera del
  repo en el commit de `DXIL_SPIRV_COMMIT` del workflow, y se le da su
  ruta; además `llvm-mc` y `llvm-objcopy`):
  `LARP_DXIL_SPIRV=/ruta/dxil-spirv cargo test -p larp-shader --test dxil_spirv -- --ignored`.
  Lo que falla y se acepta está en
  `crates/larp-shader/tests/dxil_spirv/known.txt`.
- Dos ajustes del traductor (`LARP_SHADER_OPT`) ejecutados uno contra
  otro, byte a byte, en un dispositivo Vulkan (aquí `lavapipe`: paquete
  `mesa-vulkan-drivers`; además `dxil-spirv`, `llvm-mc` y `llvm-objcopy`):
  `LARP_DXIL_SPIRV=/ruta/dxil-spirv cargo test --release -p larp-shader
  --test spirv_run -- --ignored settings_run_alike --nocapture` (dos
  minutos). Es la prueba que debe pasar todo cambio de la traducción que
  diga dar los mismos bits (`docs/fork.md`, fase 15). El redondeo a f16,
  para todos los f32: `cargo test --release -p larp-shader --test
  f16_rounding -- --ignored`.
- Cuánto abulta una traducción frente al programa de consola
  (instrucciones por clase, DXIL y, con `dxil-spirv`, SPIR-V; necesita
  `llvm-bcanalyzer`): `cargo run --release -p larp-shader --example
  shader_cost -- --fixtures --opcodes`, o con rutas de archivos del
  título en el PC donde están (`docs/fork.md`, fase 14).
- Tocar cualquier archivo de `crates/larp-shader/src` cambia la clave de la
  caché de traducciones (`larp_shader::sources`): todos los usuarios
  recompilan sus shaders en el siguiente arranque. Las pruebas van en
  `crates/larp-shader/tests/`, que no entra en esa clave.
- `larp-gpu`, `larp-hle` y `apps/larp` solo se enlazan en Windows, pero se
  comprueba desde Linux que compilan: `tools/check-windows.sh` (medio minuto
  todo el workspace con sus pruebas; acepta otro comando, p. ej.
  `tools/check-windows.sh clippy -p larp-gpu`). Se ejecuta antes de cada
  push. Las pruebas que ejecutan shaders en la GPU o en WARP son solo de
  Windows.
- Windows y Linux se compilan y se prueban en los dos PCs del usuario, por
  sus sesiones remotas; **GitHub Actions no se usa** (está desactivado en
  el fork: no lanzar, reactivar ni esperar ejecuciones). El archivo
  `.github/workflows/build.yml` se conserva como la lista de pruebas y el
  entorno de cada una.
  - Windows, sesión «LarpWindow», clon `C:\Users\joy\CodeProject\larp`:
    `cargo build --release -p larp`, `cargo test --workspace --no-fail-fast`
    y las pruebas del dispositivo de la capa (las del paso «Tests on the
    layer's host device» del workflow, de una en una, con su entorno) en
    la tarjeta real.
  - Linux, sesión «LinuxLarp», clon `/home/joy/GTA6/Larp`:
    `./linux/build.sh` y `./linux/run.sh --dry-run`.
  - Las pruebas con shaders corren ahí en tarjetas reales; `LARP_WARP_DLL`
    (ruta completa al `d3d10warp.dll` del paquete Microsoft.Direct3D.WARP)
    solo hace falta en una máquina sin GPU.
  - Se empuja al cerrar un bloque, con `tools/check-windows.sh` y las
    pruebas de Linux pasadas antes: el usuario compila `main` en los dos
    PCs.
- Ponerse al día con upstream: `tools/sync-upstream.sh` (bash; no cambia el
  árbol de trabajo ni mezcla nada). Trae `upstream` y dice cuántos commits
  va `main` por detrás, qué etiquetas faltan, si la actualización obliga a
  retraducir todos los shaders (la regla de upstream, `docs/releases.md`),
  en qué archivos se pararía un merge y qué tiene `linux-test` sobre
  `main`. El merge lo hace después una persona o un agente: los conflictos
  en `crates/larp-gpu/src/pipeline` son elecciones entre dos
  comportamientos (`docs/fork.md`, fase 9).
- La semilla que lleva el build (`crates/larp-core/seed/pipeline-seed.txt`,
  claves y tamaños) se renueva con `tools/merge-seeds.py` en el PC donde
  se jugó (`docs/fork.md`, fase 9); su prueba de `larp-core` no deja
  cometer otra cosa bajo ese nombre.
- Ejecutar el título requiere archivos del juego, que no están en el repo ni
  deben estarlo (`.larp-root`).
