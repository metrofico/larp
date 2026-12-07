# Camino Vulkan: decisión de arquitectura, sonda y plan por etapas

Fase 10 del fork (`docs/fork.md`). El encargo: empezar a quitar la capa
intermedia de Linux (vkd3d-proton) haciendo que `larp` hable Vulkan él
mismo, en pasos comprobables, con `main` siempre jugable en D3D12 y con
números que digan en cada paso si compensa.

Este documento es la decisión, tomada desde el código y desde fuentes
primarias, y la evidencia que la sostiene. **No hay todavía ningún camino
Vulkan que dibuje**: lo que existe en `main` es la sonda (`larp
vulkan-probe`) y este plan. Nada del camino D3D12 cambió.

Fuentes usadas, y cómo se citan:

- El código de este repo, por archivo.
- vkd3d-proton, clonado fuera del repo en el commit `16ff748b` (4 dic
  2026; el de Proton Experimental del usuario es `2576c0b4`, no se comparó
  entre los dos). Licencia LGPL 2.1: **se estudió, no se copió nada** a
  este repo (GPL-3.0-or-later). Se cita como `vkd3d: archivo, función`.
- dxil-spirv en el commit `7ce4a2d2` (el que fija vkd3d-proton como
  submódulo y el que ya usa la prueba de la fase 3). Licencia MIT
  (`LICENSE.MIT`).
- La salida de la sonda en los dos PCs del usuario, completa en
  `docs/vulkan-probe/`.
- Los SDK de los fabricantes, por su árbol de archivos en GitHub:
  `NVIDIA/DLSS` `9981c635`, `GPUOpen-LibrariesAndSDKs/FidelityFX-SDK`
  `7539ae8b`, `NVIDIA-RTX/Streamline` `625db07d`.
- `learn.microsoft.com` no se alcanza desde la sesión; lo de D3D12 se cita
  por el código del repo, que ya lo cita.

## Resumen

1. **Camino elegido: un backend de Vulkan dentro del mismo ejecutable de
   Windows** (opción A), que llama a `vulkan-1.dll`: en Windows es el
   driver del fabricante; bajo Proton es winevulkan, que pasa las llamadas
   al driver del host (RADV). El cargador, la memoria (`watch.rs`), y todo
   `larp-hle` quedan como están. Un ejecutable nativo de Linux (opción B)
   sería reescribir la parte de Wine que el título usa: descartado, abajo
   con los archivos que lo dicen.
2. **La premisa de (A) está comprobada en los dos PCs** con la sonda: el
   proceso carga `vulkan-1.dll`, ve la tarjeta, crea un dispositivo con
   todo lo que el inventario pide, y eso convive con un dispositivo D3D12
   vivo en el mismo proceso (bajo Proton, el de vkd3d-proton). Tabla en
   «La sonda».
3. **D3D12 y Vulkan a la vez, sí para las pruebas; para el título, uno u
   otro por ejecución.** Los dos dispositivos conviven en un proceso (es lo
   que necesitan las pruebas de equivalencia), pero un frame del título no
   se puede repartir entre dos dispositivos sin compartir cada textura y
   cada búfer entre ellos. Bajo Proton existe además una tercera vía
   (opción C, la interfaz de interoperación de vkd3d-proton), evaluada
   abajo: no se elige como camino, se deja anotada.
4. **Shaders: primero seguir escribiendo DXIL y convertirlo con dxil-spirv
   como biblioteca** (MIT, es lo que hace vkd3d-proton y lo que ya valida
   la prueba de la fase 3 sobre 745 traducciones). Un emisor propio de
   SPIR-V es una segunda etapa que solo se justifica si la medición dice
   que la conversión pesa.
5. **El techo, dicho sin adornos.** En el PC de Linux la tarjeta tiene
   trabajo en cola del 84 al 97 % del frame en las escenas cargadas (70 %
   en el bloque más ligero). Quitar una capa de CPU no
   sube los fps donde manda la tarjeta. Donde puede rendir: escenas con
   muchos draws donde manda la CPU, procesadores más modestos, y sobre
   todo el camino de compilación de pipelines (el arranque de horas tras
   cada cambio de traductor o de Proton). En Windows no hay capa que
   quitar: ahí D3D12 es nativo y el camino Vulkan no promete nada; sirve
   para probar en la tarjeta de NVIDIA lo mismo que correrá en Linux.
6. **Tamaño real del trabajo**: `crates/larp-gpu` son 129.238 líneas en 138
   archivos; 66 nombran tipos de D3D12 o DXGI, pero las llamadas al host
   son unas 880 en 46 archivos, de 127 métodos distintos, y 304 de ellas
   están en `host.rs`. vkd3d-proton, que hace ese mismo trabajo para todo
   D3D12, son 94.033 líneas de C en `libs/vkd3d` más 47.772 de dxil-spirv.
7. **Siguiente etapa recomendada**: la etapa 1 del plan (shaders de cómputo
   traducidos, ejecutados en Vulkan y comparados byte a byte con D3D12 en
   la misma tarjeta), precedida de una medición de una tarde: un perfil
   por módulo en el PC de Linux que diga cuánto del tiempo de CPU del
   frame está dentro de vkd3d-proton. Ese número es el techo de todo esto
   y hoy no existe.

## 1. Qué «camino Vulkan»

### (A) Backend de Vulkan en el mismo ejecutable de Windows

`larp.exe` sigue siendo un ejecutable de Windows. En lugar de (o además
de) `D3D12CreateDevice` (`crates/larp-gpu/src/host.rs`,
`create_host_device`), abre `vulkan-1.dll` y crea un `VkDevice`.

- En Windows, `vulkan-1.dll` es el cargador de Khronos sobre el driver del
  fabricante.
- Bajo Proton, `vulkan-1.dll` es de Wine (winevulkan) y entrega las
  llamadas al driver del host. La sonda lo ve así: `system: Wine 11.0`,
  `driver: MESA_RADV "radv" "Mesa 26.3.1-arch3.5"`.

Lo que **no** cambia, y es casi todo lo que no es `larp-gpu`:

- `larp-loader`: el título se carga como un módulo real de Windows; el
  cargador del sistema lo mapea, lo reubica, reserva su TLS estático y
  registra sus tablas de unwind (`crates/larp-loader/src/lib.rs`, cabecera;
  `prepare.rs`, `tls.rs`).
- `larp-hle`: las APIs de consola, y por debajo las de Windows que el
  título importa y que la capa deja pasar al sistema
  (`crates/larp-hle/src/host.rs`, `HostPolicy`).
- La memoria: el diario de escrituras (`MEM_WRITE_WATCH`, `GetWriteWatch`),
  las guardas con manejador de excepciones y las vistas de sección
  (`crates/larp-gpu/src/watch.rs`, `safecopy.rs`, `vmcalls.rs`,
  `wcdemand.rs`; `crates/larp-hle/src/modules/xmem.rs`). Son de la CPU: no
  dependen de qué API habla con la tarjeta.

### (B) Ejecutable nativo de Linux (ELF)

Lo que habría que sustituir, leído en el código:

| Pieza | Qué usa hoy de Windows | Dónde |
|---|---|---|
| Cargar el exe del título (PE32+ de x86-64) | `LoadLibrary` de una copia parcheada: mapeo, reubicaciones, TLS estático y tablas de unwind las hace el cargador de Windows; depuradores y volcados ven el módulo | `larp-loader/src/lib.rs`, `prepare.rs`, `tls.rs`, `windows.rs`: 16 de sus 19 archivos usan Win32 |
| La ABI con la que el código del título llama | Convención de Windows x64, `gs:` apuntando al TEB, excepciones SEH y de C++ con las tablas del sistema (`crash.rs`, `stacks.rs`) | `larp-loader` |
| Las DLL de Windows que el título importa y la capa deja pasar | `kernel32`, `kernelbase`, `ntdll`, `ucrtbase`, `vcruntime140*`, `msvcp140*`, `ws2_32`, `bcrypt`, `crypt32`, `winhttp`, `ole32`, `advapi32`, `dbghelp`, los conjuntos `api-ms-win-*`, XAudio2, Media Foundation | `larp-hle/src/host.rs`, `HostPolicy::default` |
| El runtime de la capa | Hilos, esperas, archivos, secciones, registro: 26 de los 57 archivos de `larp-hle` usan Win32 | `larp-hle/src/modules/*` |
| El espejo de la memoria | `VirtualAlloc(MEM_WRITE_WATCH)`, `GetWriteWatch`, `VirtualProtect` y manejador vectorial, `MapViewOfFile3` con placeholders | `larp-gpu/src/watch.rs`, `larp-hle/src/modules/xmem.rs` |
| Los SDK de los fabricantes | DLL de Windows cargadas por nombre: `nvngx_dlss.dll`, `amd_fidelityfx_loader_dx12.dll`, Streamline | `larp-gpu/src/dlss.rs`, `ffx.rs`, `slfg.rs` |

Es decir: (B) no es «compilar para Linux». Es escribir un cargador de PE,
un TEB, el desenrollado de excepciones de Windows y una implementación de
cientos de funciones de `kernel32`/`ntdll`/CRT con la semántica exacta que
el código del título espera. Eso ya existe y se llama Wine (regla 1 de
`CLAUDE.md`). La forma realista de «nativo en Linux» es la que ya hay:
`larp.exe` bajo Wine; lo único de esa pila que es de gráficos y que `larp`
puede dejar de usar es vkd3d-proton, y eso es (A).

**Descartado (B).** Además no serviría a Windows, y (A) sí.

### (C) La interoperación de vkd3d-proton (solo bajo Proton)

Encontrado al leer vkd3d-proton, y comprobado por la sonda en el PC de
Linux: su dispositivo D3D12 responde a cinco interfaces propias
(`vkd3d: include/vkd3d_device_vkd3d_ext.idl`):

- `ID3D12DXVKInteropDevice::GetVulkanHandles`: el `VkInstance`, el
  `VkPhysicalDevice` y el `VkDevice` que vkd3d-proton usa por debajo.
- `GetVulkanResourceInfo`, `GetVulkanImageLayout`, `GetVulkanHeapInfo`: el
  objeto de Vulkan que hay bajo un `ID3D12Resource` o un `ID3D12Heap`.
- `ID3D12DXVKInteropDevice1::BeginVkCommandBufferInterop`: el
  `VkCommandBuffer` de una lista D3D12 abierta, para grabar Vulkan en ella.
  Al pedirlo, vkd3d-proton da por perdido todo su estado de esa lista
  (`vkd3d: libs/vkd3d/device_vkd3d_ext.c`,
  `d3d12_dxvk_interop_device_BeginVkCommandBufferInterop`:
  `d3d12_command_list_invalidate_all_state`; avisa de que «may not work
  inside a D3D12 render pass»).

Con eso `larp` podría, sin duplicar ningún recurso, grabar en Vulkan solo
el tramo caliente (los draws) y dejar todo lo demás en D3D12. Por qué **no**
se elige como camino:

- Solo existe bajo vkd3d-proton: en Windows no hay nada equivalente, así
  que nada de ello se podría probar en el PC de NVIDIA ni en GitHub.
- El tramo caliente son los draws dentro de un pase de render, justo donde
  la propia interfaz avisa de que puede no funcionar, y cada entrada y
  salida le cuesta a vkd3d-proton rehacer su estado.
- Deja la capa dependiendo de detalles internos de otra (layouts, heaps),
  que es lo contrario de lo que pide el usuario.

Queda anotada porque es la única forma de medir barato, en el juego real,
cuánto cuesta vkd3d-proton en un tramo concreto. No se hizo nada con ella.

### D3D12 y Vulkan a la vez

- **En un proceso, los dos dispositivos conviven** (sonda, los dos PCs).
  Es lo que necesitan las pruebas de equivalencia: el mismo shader y los
  mismos datos por los dos caminos, en la misma tarjeta, y comparar.
- **Para el título, uno u otro por ejecución** (`LARP_HOST_API`, aún sin
  implementar). Las piezas de `larp-gpu` se pasan recursos unas a otras
  sin parar (una textura del título la sube `texevents`, la nombra una
  vista de `descriptor`, la lee un draw de `draw.rs`, la copia `planes`
  para presentar). Repartir un frame entre dos dispositivos exigiría que
  cada uno de esos recursos fuera memoria compartida entre APIs
  (`VK_KHR_external_memory_win32`, que los dos PCs tienen) y sincronizar
  dos colas. Es más trabajo que migrar la pieza, y más lento que cualquiera
  de los dos caminos solos.
- Consecuencia para el plan: hasta que el camino Vulkan no tenga todas las
  piezas que el título usa para llegar al menú, se verifica con pruebas
  sobre el dispositivo (como las de las fases 1 a 7), no con el juego.

## 2. La sonda (`larp vulkan-probe`)

`apps/larp/src/vulkanprobe.rs`. No dibuja y no cambia nada de la capa.
Abre `vulkan-1.dll`, y por cada tarjeta dice driver, extensiones y
características del inventario, límites, memoria y familias de colas; crea
un dispositivo con las que hay; le pregunta si admite arrays de
descriptores del tamaño de los heaps de la capa (2^21 vistas, 2.048
samplers, `crates/larp-gpu/src/descriptor/host.rs`) escritos mientras
están enlazados; y señala y espera un semáforo de línea de tiempo (lo que
sería un fence). Antes crea un dispositivo D3D12 y lo mantiene vivo, como
hace la capa; al final le pregunta si fue retirado y le hace señalar un
fence por una cola. `--no-d3d12` omite esa parte.

Cómo se ejecuta:

- Windows: `target\release\larp.exe vulkan-probe`.
- Linux: `./linux/run.sh --vulkan-probe --no-tail`. Ejecuta `larp.exe
  vulkan-probe` bajo Proton con el mismo prefijo y el mismo entorno que el
  título (es la misma secuencia de `run.sh`, que al final lanza la sonda en
  vez del título); la salida queda en `vulkan-probe.log` de la carpeta de
  datos y `play.log` no se toca.

Dependencia nueva, solo de `apps/larp`: `ash` 0.38.0+1.3.281 (enlaces de
Vulkan para Rust; MIT o Apache-2.0; pide Rust 1.69, el repo fija 1.98.1).
Sin su característica `loaded`: el cargador se abre con `LoadLibraryA`, así
que no arrastra `libloading` ni ningún otro crate. Compila para
`x86_64-pc-windows-msvc` con `tools/check-windows.sh`, con `cargo-xwin` en
el PC de Linux y con MSVC en el de Windows.

### Resultado en los dos PCs

Salidas completas: `docs/vulkan-probe/linux-rx9060xt-radv.txt` y
`docs/vulkan-probe/windows-rtx5070ti.txt`. Las dos ejecuciones terminaron
con código 0 y sin ninguna línea `FAILED`, con y sin `--no-d3d12`.

| Qué | Linux: RX 9060 XT bajo Proton | Windows: RTX 5070 Ti Laptop |
|---|---|---|
| Sistema | Wine 11.0 (Proton Experimental); `vulkan-1.dll` es winevulkan | Windows; `vulkan-1.dll` es el cargador del sistema |
| Cargador de Vulkan | instancia 1.4.0 | instancia 1.4.357 |
| Tarjetas que ve | 1 | 2: la NVIDIA y la integrada de Intel (también sondeada, en el archivo) |
| Driver | RADV, «Mesa 26.3.1-arch3.5», Vulkan 1.4.363, conformidad 1.4.5.3 | NVIDIA 621.47, Vulkan 1.4.357, conformidad 1.4.3.3 |
| Extensiones del inventario (59) | 54 sí. No: `VK_EXT_pageable_device_local_memory` y las cuatro de NVIDIA (`VK_NV_low_latency2`, `VK_NVX_binary_import`, `VK_NVX_image_view_handle`, `VK_NV_optical_flow`) | 57 sí. No: `VK_EXT_shader_stencil_export`, `VK_AMD_anti_lag` |
| Características consultadas (121) | Todas sí salvo 4: ASTC HDR, construcción de estructuras indirecta y en la CPU, consultas de mesh shaders | Todas sí salvo 3: ASTC HDR y las dos de estructuras |
| Dispositivo con 20 extensiones del inventario y todas las características anunciadas | Creado; una cola de cada familia, en reposo | Creado; igual |
| Arrays de 2^21 descriptores escritos estando enlazados, por tipo (imagen muestreada, de almacenamiento, búferes de texels, uniformes, de almacenamiento, estructuras), y 2.048 samplers | Admitidos todos (`vkGetDescriptorSetLayoutSupport`); máximo por conjunto 8.388.606 | Admitidos todos según esa consulta, **pero el límite que declara por conjunto es 1.048.576** (`maxDescriptorSetUpdateAfterBind*`): menos que 2^21. Es el mismo tope que la capa ya respeta en D3D12 con NVIDIA (1.000.000, `PORTABLE_VIEWS`). Con búferes de descriptores no hay tope por cuenta (rango de 1 TiB) |
| `VK_EXT_descriptor_buffer` | Sí. Descriptor de 16 bytes (búferes, samplers) o 32 (imágenes); rango de 4 GiB por búfer | Sí. Descriptor de 4 bytes (imágenes, samplers), 8 (uniformes) o 16; rango de 1 TiB |
| Semáforo de línea de tiempo señalado y esperado | Sí | Sí |
| Subgrupos (ondas) | 64 por defecto, de 32 a 64, exigible en cómputo, píxel, task y mesh | 32, fijo |
| Alineación mínima de un búfer de almacenamiento | 4 bytes | 16 bytes |
| Recursos dispersos | Sí, con residencia y alias; 128 TiB de espacio | Sí, igual; 1 TiB |
| Formatos D24 | **No existen** | Sí |
| Memoria | 16.304 MiB locales (presupuesto 15.211), 16.004 MiB del sistema | 11.944 MiB locales (presupuesto 11.176), 18.347 MiB del sistema |
| Colas | 1 gráfica (con cómputo, transferencia y dispersos), 4 de cómputo y transferencia, vídeo | 16 gráficas, 8 de cómputo, 2 de transferencia, vídeo, flujo óptico |
| **Dispositivo D3D12 vivo al lado** | Es el de vkd3d-proton (responde a sus cinco interfaces de interoperación). Tras crear y destruir el de Vulkan: no retirado, y un fence señalado por una cola suya se alcanzó | Es el de Microsoft/NVIDIA (ninguna interfaz de vkd3d-proton). Igual: no retirado, fence alcanzado |

Lo que la tabla permite afirmar:

- La premisa de (A) se cumple en los dos PCs, incluida la convivencia con
  D3D12 en el proceso.
- **En RADV no falta nada de lo que la capa usa hoy**, y el PC de Linux es
  donde el camino Vulkan tendría sentido.
- Las dos tarjetas difieren en cosas que el diseño tiene que absorber
  desde el principio: el tamaño del heap de vistas (como hoy), el tamaño
  de un descriptor (4 a 32 bytes: el heap de la capa no puede suponer un
  tamaño), la alineación de búferes, el tamaño de onda (como hoy), D24 en
  AMD, y `VK_EXT_shader_stencil_export` en NVIDIA.
- La sonda no ejecuta nada en la tarjeta salvo una espera: dice que el
  driver acepta crear el dispositivo, no que cada característica funcione.

## 3. La costura: cómo toca `larp-gpu` al host

Contado sobre `crates/larp-gpu/src` en `638c4ac` (script fuera del repo;
las líneas de comentario no cuentan para las columnas de tipos y
llamadas):

- 138 archivos, 129.238 líneas (218 pruebas dentro).
- 66 archivos nombran tipos de D3D12 o de DXGI: 715 menciones de
  interfaces `ID3D12*` (370 son `ID3D12Resource`), 1.625 de constantes y
  estructuras `D3D12_*`, 436 de DXGI.
- **Llamadas a métodos del host: unas 880 en 46 archivos, de 127 métodos
  distintos** (930 llamadas de método en PascalCase, de las que 48 son
  HLSL dentro de cadenas). 304 están en `host.rs`.

La diferencia entre «66 archivos con tipos» y «880 llamadas» es la noticia
buena del inventario: el camino por draw no llama al host por cada vista.
La firma raíz de la capa declara los heaps **indexados directamente**
(`D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED` y
`SAMPLER_HEAP_DIRECTLY_INDEXED`, `pipeline/host.rs`): los shaders
traducidos leen `ResourceDescriptorHeap[i]`, y un draw solo pone
constantes raíz, vistas raíz, estado y el pipeline. En todo `larp-gpu` hay
3 llamadas a `SetGraphicsRootDescriptorTable`. La noticia mala es la otra
columna: los **tipos** de D3D12 (estados de recurso, formatos DXGI,
descripciones) viajan por las estructuras propias de la capa
(`HostTexture`, `HostPipeline`, `GraphicsState`, `View`), y eso no se
cambia con un `trait`.

| Subsistema | Archivos (con tipos D3D12) | Líneas | Llamadas al host | Archivos principales |
|---|---|---|---|---|
| Dispositivo, colas, fences, envío | 12 (7) | 18.918 | 326 | `host.rs`, `queue.rs`, `fence.rs`, `allocators.rs`, `frame.rs` |
| Grabación de comandos | 15 (8) | 17.775 | 122 | `list.rs`, `draw.rs`, `barriers.rs`, `indirect.rs`, `query.rs` |
| Pipelines | 14 (6) | 10.999 | 39 | `pipeline.rs`, `pipeline/host.rs`, `pipeline/make.rs`, `pipeline/blobs.rs` |
| Descriptores, vistas, samplers | 13 (7) | 12.317 | 49 | `descriptor.rs`, `descriptor/host.rs`, `sampler.rs`, `heaps.rs` |
| Recursos, texturas colocadas, heaps, sparse | 25 (13) | 25.115 | 64 | `resource.rs`, `texheap.rs`, `sparse.rs`, `texevents.rs`, `mips.rs`, `cardmem.rs` |
| Espejo de la memoria del título | 15 (6) | 15.423 | 34 | `shadow.rs`, `copyback.rs`, `watch.rs`, `pieces.rs` |
| Trazado de rayos | 2 (1) | 5.449 | 110 | `rt.rs`, `bvh.rs` |
| Escaladores, generación de frames, SDK de fabricantes | 15 (11) | 11.764 | 109 | `dlss.rs`, `fsr.rs`, `ffx.rs`, `dlssfg.rs`, `fsrfg.rs`, `slfg.rs`, `mvfg.rs`, `reflex.rs` |
| Swap chain, present, overlay, HDR | 14 (6) | 5.868 | 69 | `planes.rs`, `overlay.rs`, `output_mode.rs`, `hdr.rs`, `capture.rs` |
| Medición y registro | 13 (3) | 5.610 | 8 | `framecosts.rs`, `cardzones.rs`, `copystat.rs`, `stall.rs` |

Además, fuera de las llamadas: 8 archivos llevan pases propios en HLSL
compilados con `D3DCompile` en el primer uso (`host.rs`, `indirect.rs`,
`carddetile.rs`, `mvfg.rs`, `sharpen.rs`, `planes.rs`, `overlay.rs`,
`rt.rs`). En Vulkan cada uno necesita SPIR-V: o `dxc
-spirv` en el build (como ya compila `shaders/replace`), o el mismo
conversor de la sección 5 si se compilan a DXIL.

## 4. De D3D12 a Vulkan, pieza por pieza

Para cada pieza: en qué se apoya la capa hoy, a qué corresponde en Vulkan,
cómo lo hace vkd3d-proton (lo que hagamos tiene que igualarlo o mejorarlo)
y qué dicen las dos tarjetas (columna de la sonda).

| Pieza | D3D12 que usa la capa | Vulkan | Cómo lo hace vkd3d-proton | RX 9060 XT (RADV) | RTX 5070 Ti |
|---|---|---|---|---|---|
| Dispositivo y colas | Dos colas del host (gráfica y cómputo) más una de copia, un fence por cola (`host.rs`, `Host`) | Colas por familia; `VkSemaphore` de línea de tiempo (núcleo 1.2) como fence | `vkd3d: libs/vkd3d/command.c`, `d3d12_fence_*`; un hilo por cola que envía | 1 cola gráfica, 4 de cómputo+transferencia; semáforo señalado y esperado | 16 colas gráficas, 8 de cómputo, 2 de transferencia; semáforo señalado y esperado |
| Barreras | Barreras mejoradas (`ID3D12GraphicsCommandList7::Barrier`, exigidas: `host.rs` rechaza un host sin ellas; `barriers.rs`) | Layouts de imagen y `VK_KHR_synchronization2` (núcleo 1.3). Las barreras mejoradas de D3D12 ya tienen la forma de las de Vulkan (sync, access, layout) | `vkd3d: command.c`, `d3d12_command_list_Barrier` | `synchronization2` sí; `VK_KHR_unified_image_layouts` sí | `synchronization2` sí; `VK_KHR_unified_image_layouts` sí |
| Heaps de descriptores | Un heap de vistas de 1.000.000 (NVIDIA) o 2^21 (AMD) y uno de 2.048 samplers, indexados directamente por los shaders (`descriptor/host.rs`, `PORTABLE_VIEWS`, `UNCAPPED_VIEWS`, `SAMPLERS`) | `VK_EXT_descriptor_buffer` (el heap es memoria que la capa escribe) con `VK_EXT_mutable_descriptor_type`; o conjuntos «update after bind» de indexado de descriptores (núcleo 1.2) | `vkd3d: libs/vkd3d/state.c`, `vkd3d_bindless_state_get_bindless_flags`; con búferes de descriptores y tipo mutable anuncia «ultra-fast path for descriptor copies» | Las dos vías; arrays de 2^21 de cada tipo admitidos; descriptor de 16 o 32 bytes | Las dos vías; conjuntos limitados a 1.048.576 por tipo; descriptor de 4 a 16 bytes |
| Vistas y constantes raíz | Constantes raíz por etapa para el «user data», vistas raíz (`pipeline/host.rs`) | Push constants (`maxPushConstantsSize`), `VK_KHR_push_descriptor`, o direcciones de búfer (`bufferDeviceAddress`) | `state.c`: `VKD3D_RAW_VA_ROOT_DESCRIPTOR_*` (direcciones crudas) o push descriptors, según fabricante | push constants 256 bytes; push descriptors sí | push constants 256 bytes; push descriptors sí |
| Descriptores nulos | Ranuras nulas al final del heap (`descriptor/host.rs`, `probe_view_limit`; `nullviews.rs`) | `VK_EXT_robustness2`, `nullDescriptor` | Exigido: `vkd3d: libs/vkd3d/device.c` («Null descriptor in VK_EXT_robustness2 ... is required») | sí | sí |
| Texturas colocadas | `CreatePlacedResource` sobre heaps de D3D12 Memory Allocator (`texheap.rs`, `d3d12ma/`, `build.rs`) | `vkBindImageMemory` sobre `VkDeviceMemory` con un asignador (abajo, «Asignador») | Asignador propio: `vkd3d: libs/vkd3d/memory.c`, `vkd3d_memory_allocator_init`; `resource.c`, `d3d12_resource_create_placed` | `bufferImageGranularity` 1 | `bufferImageGranularity` 1.024 |
| Búferes reservados | `CreateReservedResource` y `UpdateTileMappings` en teselas de 64 KiB (`sparse.rs`: estructuras de rayos y geometría en streaming) | Recursos dispersos: `sparseBinding`, `sparseResidencyBuffer`, `vkQueueBindSparse` | `vkd3d: command.c`, `d3d12_command_queue_UpdateTileMappings` → `vkQueueBindSparse` | sí, con `sparseResidencyAliased`; hay colas con `SPARSE_BINDING` | sí |
| Presupuesto de memoria | `IDXGIAdapter3::QueryVideoMemoryInfo` (`cardmem.rs`) | `VK_EXT_memory_budget` | — | sí (16.304 MiB locales, presupuesto 15.211) | sí (11.944 MiB locales, presupuesto 11.176) |
| Memoria del título como búfer | No se usa (fase 2: `OpenExistingHeapFromAddress`, solo diagnóstico) | `VK_EXT_external_memory_host` importa memoria del proceso | Así implementa vkd3d-proton ese mismo heap: `vkd3d: libs/vkd3d/heap.c` y `device.c` (`D3D12_FEATURE_EXISTING_HEAPS` = tiene la extensión) | sí, alineación 4.096 | sí, alineación 4.096 |
| Pipelines gráficos | `CreateGraphicsPipelineState`/`CreatePipelineState` con el estado del título (`pipeline/host.rs`, `GraphicsState`) | `vkCreateGraphicsPipelines` con render dinámico (núcleo 1.3); estado dinámico (`VK_EXT_extended_dynamic_state*`) para tener menos pipelines; `VK_EXT_graphics_pipeline_library` | `vkd3d: state.c` (8.417 líneas), `d3d12_pipeline_state_*` | todo sí | todo sí |
| Blobs de pipeline | `GetCachedBlob` por pipeline, guardado en disco (`pipeline/blobs.rs`) | `VK_KHR_pipeline_binary`, o `VkPipelineCache` | El blob que entrega a la capa lleva el SPIR-V comprimido y datos de `VkPipelineCache`, y en su cabecera `vkd3d_build` y `vkd3d_shader_interface_key` (`vkd3d: libs/vkd3d/cache.c`, `struct vkd3d_pipeline_blob`): un blob de otra versión de vkd3d-proton se rechaza | `VK_KHR_pipeline_binary` sí | `VK_KHR_pipeline_binary` sí |
| Tamaño de onda | `WaveSize(64)` en cómputo donde el host lo admite (`host.rs`: `wave lanes`; `larp-shader` `set_host_max_wave`) | `VK_EXT_subgroup_size_control` (núcleo 1.3): `requiredSubgroupSize` | `vkd3d: state.c`, `VkPipelineShaderStageRequiredSubgroupSizeCreateInfo` | subgrupos de 32 a 64, exigible en cómputo, píxel, task y mesh | 32 fijo, exigible en todas las etapas |
| Mesh shaders | `DispatchMesh` (`draw.rs`), shader model 6.6 (`host.rs`, `mesh_shaders`) | `VK_EXT_mesh_shader` | `vkd3d: command.c`, `d3d12_command_list_DispatchMesh` → `vkCmdDrawMeshTasksEXT` | sí (256 vértices y 256 primitivas por meshlet) | sí (256 y 256) |
| Trazado de rayos | Estructuras de aceleración del host y consultas en línea (DXR 1.1) en shaders de cómputo y píxel (`rt.rs`, `bvh.rs`; `larp-shader` `emit/rayquery.rs`) | `VK_KHR_acceleration_structure` + `VK_KHR_ray_query` (+ `VK_KHR_deferred_host_operations`) | `vkd3d: libs/vkd3d/acceleration_structure.c`, `vkd3d_acceleration_structure_convert_inputs` | sí; sin construcción indirecta ni en la CPU | sí; igual |
| Límites de profundidad | `OMSetDepthBounds` (`draw.rs`) | característica `depthBounds` | `vkd3d: command.c`, `d3d12_command_list_OMSetDepthBounds` | sí | sí |
| Formatos de profundidad | D16, D24S8, D32, D32S8 del título (`resource.rs`) | Los mismos, si el driver los tiene | — | **D24 no existe** (ni `D24_UNORM_S8_UINT` ni `X8_D24`): hay que usar D32 | todos |
| `ExecuteIndirect` | Firmas de comandos y un pase propio que recorta los argumentos (`indirect.rs`, `signature.rs`) | `vkCmdDrawIndexedIndirectCount` (núcleo 1.2); `VK_EXT_device_generated_commands` para firmas con estado | `vkd3d: command.c`, `d3d12_command_list_ExecuteIndirect` | las dos | las dos |
| Consultas y reloj | Timestamps, oclusión (`query.rs`, `cardzones.rs`), `GetClockCalibration` | Pools de consultas; `VK_KHR_calibrated_timestamps` | — | sí, 64 bits | sí, 64 bits |
| Swap chain | `CreateSwapChainForHwnd`, `Present`, `ResizeBuffers`, HDR (`host.rs` `Presenter`, `planes.rs`, `hdr.rs`) | `VK_KHR_win32_surface` + `VK_KHR_swapchain`, `VK_EXT_swapchain_colorspace`, `VK_EXT_hdr_metadata` | `vkd3d: libs/vkd3d/swapchain.c` (4.130 líneas), `dxgi_vk_swap_chain` | todo sí | todo sí |
| Latencia | Reflex por NVAPI (`reflex.rs`) | `VK_NV_low_latency2` (NVIDIA), `VK_AMD_anti_lag` (AMD) | `swapchain.c`, `dxgi_vk_swap_chain_init_low_latency` | Anti-Lag sí, Reflex no | Reflex sí, Anti-Lag no |
| Dispositivo perdido | DRED, la capa de depuración (`host.rs`, `tdr.rs`) | `VK_EXT_device_fault`, capas de validación | `vkd3d: libs/vkd3d/breadcrumbs.c` | sí | sí |

### Asignador

`crates/larp-gpu/build.rs` compila D3D12 Memory Allocator (C++, MIT) con
dos funciones propias (`d3d12ma/shim.cpp`). Para Vulkan, sin reinventar:
Vulkan Memory Allocator (mismo autor, AMD, MIT; se compilaría igual, con
`cc`) o el crate `gpu-allocator` (Rust puro, con soporte de `ash`). No se
eligió: es de la etapa 3, y hay que decidirlo con lo que `texheap.rs`
necesita (bloques de un tamaño, dos pools, piezas de 4 KiB), que es
exactamente lo que D3D12MA ya da y VMA también declara. vkd3d-proton usa
un asignador propio (`memory.c`), no VMA.

### Escaladores y generación de frames: qué reciben y qué forma de Vulkan tienen

Todos reciben objetos de D3D12 (`ID3D12Device`, `ID3D12GraphicsCommandList`,
`ID3D12Resource`) y registran en la lista del título.

| Pieza | Hoy | Forma en Vulkan | Estado |
|---|---|---|---|
| DLSS (`dlss.rs`, NGX) | `NVSDK_NGX_D3D12_*` | El SDK tiene la API de Vulkan (`include/nvsdk_ngx_vk.h`, `nvsdk_ngx_helpers_vk.h` en `NVIDIA/DLSS`) | Existe. Sin probar. Solo importa en Windows (el PC de Linux es AMD) |
| DLSS frame generation (`dlssfg.rs`) | NGX DLSS-G sobre D3D12, ritmo propio | `nvsdk_ngx_helpers_dlssg_vk.h` existe en el SDK | Existe la cabecera. Sin probar |
| Streamline (`slfg.rs`) | Proxies de dispositivo D3D12 y de fábrica DXGI | Streamline documenta Vulkan (`docs/ProgrammingGuideManualHooking.md`) | Sin evaluar; es opcional hoy (`LARP_FG_BACKEND=streamline`) |
| FSR 3.1/4 y su generación de frames (`fsr.rs`, `fsrfg.rs`, `ffx.rs`) | `amd_fidelityfx_loader_dx12.dll` y sus bibliotecas `_dx12` | El SDK trae `api/include/vk/ffx_api_vk.h` y los binarios firmados `amd_fidelityfx_loader_vk.dll`, `amd_fidelityfx_upscaler_vk.dll`, `amd_fidelityfx_framegeneration_vk.dll`; el documento de FSR 4 nombra «SPIR-V Target: universal 1.5 for Vulkan» | Existe. **Sin probar que FSR 4 funcione por Vulkan bajo Proton en RADV**: es el escalador que usa el PC de Linux, y es un riesgo de la etapa 8 que puede decidir el proyecto |
| Reflex / Anti-Lag (`reflex.rs`) | NVAPI | `VK_NV_low_latency2`, `VK_AMD_anti_lag` | Sonda: arriba |
| Pases propios (`mvfg.rs`, `sharpen.rs`, NIS) | HLSL por `D3DCompile` | SPIR-V (sección 3) | Trabajo propio, pequeño |

## 5. Shaders

Hoy: el programa de consola (GFX10) se traduce a un módulo DXIL
(`larp_shader::emit::translate`, `crates/larp-shader/src/emit/`). En
Windows lo lee D3D12; en Linux lo lee vkd3d-proton, que lo convierte a
SPIR-V con dxil-spirv (`vkd3d: libs/vkd3d-shader/dxil.c`) para RADV.

Dónde está la costura dentro del traductor, mirado en el código:

- `emit/lower.rs` (15.607 líneas) no escribe bytes: construye un módulo en
  memoria con el constructor de `emit/bitcode.rs` (`Module`: tipos,
  constantes, bloques, `bin`, `cmp`, `select`, `cast`, `phi`, `load`,
  `store`, `call`, `terminate`). Son 1.678 llamadas `self.s.m.*` en
  `lower.rs`. Las operaciones de D3D (`dx.op.*`: cargar de un búfer,
  muestrear, operaciones de onda) pasan por un solo sitio,
  `Shader::op` (`emit/shader.rs`), 79 llamadas desde `lower.rs` y más desde
  `sites.rs`, `wave.rs`, `rayquery.rs`.
- Los bytes salen al final: `Module::write` (bitcode de LLVM 3.7) y
  `emit/container.rs` (el contenedor DXBC con sus partes y su hash).

Así que **sí hay una costura donde enchufar un segundo emisor**: el
`Module` terminado. Un emisor de SPIR-V lo recorrería en vez de
`Module::write`, y los dos saldrían de una sola traducción. Lo que eso
cuesta de verdad no es la aritmética (un `bin` es un `OpIAdd`), sino dos
cosas:

1. **El flujo de control.** El `Module` es un grafo de bloques con saltos
   y `phi`, como LLVM. SPIR-V exige flujo estructurado (cada bucle y cada
   selección declarados con su bloque de fusión). Convertir uno en otro es
   la parte difícil de dxil-spirv: sus `cfg_structurizer*.cpp` son 4.944
   líneas. `lower.rs` conoce la estructura original del programa de
   consola, así que en teoría podría declararla al construir; hoy no lo
   hace: el `Module` no guarda esa estructura.
2. **Cada `dx.op`** con su semántica exacta (robustez de búferes, vistas
   tipadas y crudas, derivadas, operaciones de onda, consultas de rayos):
   el resto de las 47.772 líneas de dxil-spirv.

Las tres opciones:

| Opción | Qué es | Coste | Riesgo |
|---|---|---|---|
| 1. DXIL → dxil-spirv como biblioteca | El traductor no cambia. La capa enlaza dxil-spirv (API en C, `dxil_spirv_c.h`; se compila sin LLVM, con su propio lector de bitcode; MIT) y convierte cada DXIL al crear el pipeline de Vulkan, con las opciones que la capa elija para sus enlaces | Compilar C++ en `build.rs` (ya se hace con D3D12MA), unas decenas de llamadas de la API en C, y fijar el mapa de enlaces (heaps, constantes raíz, vistas raíz), que la prueba de la fase 3 ya tiene para la línea de comandos | Bajo: es el mismo conversor que hoy corre en el PC de Linux dentro de vkd3d-proton, y las 1.490 conversiones del corpus ya pasan |
| 2. Emisor propio de SPIR-V desde el `Module` | Segundo final para la misma traducción | Semanas: estructurar el flujo de control y unas 41 operaciones `dx.op` (las que alcanza el corpus) más las de mesh y rayos | Alto: es reescribir lo que dxil-spirv ya hace, y cada diferencia es un fallo de imagen que solo se ve con el juego. Toca `crates/larp-shader/src`: retraducción para todos |
| 3. Las dos, por etapas | Empezar con 1; hacer 2 solo si la medición lo pide | — | — |

**Decisión: opción 1 primero, y la 2 solo con una medición que la pida.**
Lo que la decide: con la opción 1 `crates/larp-shader/src` no se toca
(nadie retraduce, y el camino D3D12 queda idéntico por construcción); el
conversor es el que el PC de Linux ya ejecuta; y permite empezar a medir
la creación de pipelines enseguida. Lo que haría reabrirlo: que, medido, la
conversión DXIL → SPIR-V sea una parte grande del tiempo de crear un
pipeline (el SPIR-V convertido se puede guardar en la caché de la capa
junto a la traducción, así que solo se pagaría una vez por shader).

Qué se gana ya con la opción 1 frente a hoy, sin emisor propio: la capa
guardaría **su** SPIR-V y **sus** binarios de pipeline, con una clave que
no depende de la versión de vkd3d-proton. Hoy cada blob lleva
`vkd3d_build` en la cabecera (`vkd3d: cache.c`): actualizar Proton
invalida los 88.000 blobs y el siguiente arranque los compila de nuevo.

## 6. Qué sería «rendir», y cómo se mide cada etapa

Las líneas que ya existen (fase 8, `crates/larp-gpu/src/framecosts.rs`) y
qué movería cada una:

| Línea | Qué mide | Qué debería pasarle con Vulkan propio |
|---|---|---|
| `the title's ExecuteCommandLists X ms` y `submissions: preparing P ms` | La parte en serie del envío, en el hilo del título que envía. Bajo Proton incluye lo que vkd3d-proton hace dentro de `ExecuteCommandLists` | Bajar, si parte de ese tiempo es de vkd3d-proton |
| `list state and draws`, `other list calls`, `views` (ms sumados de todos los hilos, uno de cada 8 frames) | El tiempo dentro de las llamadas de lista. Bajo Proton, cada llamada de la capa a D3D12 es código de vkd3d-proton que graba Vulkan | Bajar |
| `processor time: the process X ms` | CPU total del proceso por frame | Bajar |
| `the card had work of ours queued X ms (P% of the frame)` | Cuánto del frame la tarjeta tenía trabajo | **No cambia**: es la tarjeta |
| `times between presents over the run` | El resultado | Solo mejora si lo que limita es la CPU |
| `pipelines: every queued one is made ...` con su hora, y `pipelines made by the title's threads in play` | Cuánto tarda el arranque y cuánto se compila jugando | La medida donde más se espera |

### El techo, con los números del PC de Linux

Sesión del 6 de diciembre de 2026 (RX 9060 XT, Series X, 2560x1440 con
FSR), bloques de 5 s leídos del `play.log` por la sesión de ese PC:

| Draws por frame | ms entre presents | `ExecuteCommandLists` | de ello `preparing` | Llamadas de lista (suma de hilos) | CPU del proceso por frame | Tarjeta con trabajo en cola |
|---|---|---|---|---|---|---|
| 7.293 | 39,2 | 15,6 ms | 12,4 ms | 95,6 ms en 8,9 hilos | 403 ms | 89 % |
| 5.670 | 26,2 | 9,2 ms | 6,9 ms | 61,4 ms en 9,0 hilos | 220 ms | 92 % |
| 5.283 | 27,2 | 9,0 ms | 6,6 ms | 65,6 ms en 9,0 hilos | 257 ms | 91 % |
| 1.318 | 19,6 | 7,4 ms | 3,2 ms | 34,4 ms en 9,0 hilos | 156 ms | 95 % |

Lo que dicen, y lo que no:

- La tarjeta tiene trabajo en cola entre el 84 y el 97 % del frame en los
  nueve bloques leídos salvo uno (70 %, con 1.101 draws). **Mientras eso sea así, ahorrar CPU no sube los
  fps**: el frame dura lo que tarda la tarjeta. La ganancia esperable en
  fps en esas escenas, en ese PC, hoy, es cercana a cero.
- Aviso sobre esa medida: «en cola» no es «ocupada». Un frame cuya CPU
  entrega el trabajo a trozos también deja la cola no vacía. La línea
  `host:` da su propia estimación («the card about 85% busy»), del mismo
  reloj. No hay en el log una medida que separe las dos cosas.
- La CPU no está ociosa: 403 ms de procesador por frame de 39 ms son unos
  10 núcleos ocupados, y la parte en serie del envío son 15,6 ms de 39.
  **Cuánto de eso es vkd3d-proton y cuánto es `larp` no lo dice ninguna
  línea**: bajo Proton, el tiempo de una llamada de la capa a D3D12 es
  tiempo de vkd3d-proton, y la capa lo cuenta como suyo. Ese reparto es el
  techo real del proyecto y es lo primero que hay que medir (etapa 0b).
- Un Vulkan propio no quita el trabajo del driver (RADV), solo el de
  traducir D3D12 a Vulkan: seguir el estado, copiar descriptores, convertir
  barreras. Y hay que escribirlo mejor que vkd3d-proton, que lleva años
  afinado por quien escribe el driver.

Dónde sí puede rendir:

1. **Compilación de pipelines.** El primer arranque tras actualizar son
   horas en Linux (fase 9: de 2,7 a 5,3 pipelines por segundo para 88.000).
   Con SPIR-V y binarios propios: sin conversión por pipeline dentro de
   vkd3d-proton, caché que sobrevive a las actualizaciones de Proton, y la
   posibilidad de compilar menos pipelines usando estado dinámico
   (`VK_EXT_extended_dynamic_state3`, `VK_EXT_graphics_pipeline_library`,
   que RADV tiene). Es medible sin el juego, en la etapa 1.
2. **Escenas donde manda la CPU**: muchos draws con la tarjeta holgada. En
   el PC de Linux hoy no se ha visto ninguna (el bloque de menos carga de
   tarjeta fue 70 %).
3. **Procesadores más modestos** que el Ryzen 7 5800X: no es el caso del
   usuario.
4. **Windows: nada.** Ahí no hay capa intermedia; D3D12 es el camino
   nativo del driver de NVIDIA.

Si la etapa 0b dice que vkd3d-proton es una parte pequeña de la CPU del
frame, lo honesto es parar tras la etapa 1 o 2 (lo ganado ahí en
compilación de pipelines se mide solo) y no seguir a las etapas caras.

## 7. Plan por etapas

Reglas: cada etapa tiene un interruptor o es una prueba, se ejecuta de
principio a fin (una prueba sobre el dispositivo, o el título), deja un
número, y se puede abandonar sin pérdida. Ninguna deja `main` sin poder
ejecutar el título en D3D12: el camino Vulkan vive en módulos nuevos de
`larp-gpu` detrás de una característica de cargo `vulkan` (apagada en el
build normal hasta la etapa 5) y de `LARP_HOST_API=vulkan` (por defecto
`d3d12`).

El coste es una estimación por el inventario (líneas de `larp-gpu` del
subsistema que la etapa tiene que tener en su forma de Vulkan), no un
plazo.

| Etapa | Qué | Cómo se comprueba, sin el juego | Coste | Qué puede dar |
|---|---|---|---|---|
| 0 | La sonda. **Hecha** | Ejecutada en los dos PCs | — | La premisa |
| 0b | Medición: perfil por módulo en el PC de Linux, 30 s de una escena cargada (`perf record -g` sobre el proceso, o el build `tracy`), para repartir la CPU del frame entre `larp.exe`, `d3d12core.dll` (vkd3d-proton), winevulkan y `libvulkan_radeon.so` | Es una medición con el juego; no cambia código | Una sesión | **El techo.** Si `d3d12core.dll` es menos de un décimo de la CPU del frame, las etapas 3 a 8 no compensan |
| 1 | dxil-spirv enlazado como biblioteca (característica `vulkan`), y una prueba: los programas de cómputo de `crates/larp-shader/src/emit/buffer_tests.rs` (los que hoy se ejecutan en WARP y en la tarjeta) traducidos, convertidos, ejecutados en un `VkDevice` y comparados **byte a byte** con lo que el camino D3D12 deja en el mismo búfer, en la misma tarjeta. Cronometrar crear el pipeline por cada camino | Prueba `#[ignore]` de `larp-gpu` en los dos PCs. En GitHub no (sin tarjeta; lavapipe bajo Wine sin evaluar, fase 3) | Pequeño: módulo nuevo, unas 1.000 líneas; nada de lo existente cambia | Primera prueba de equivalencia D3D12 contra Vulkan. Primer número de creación de pipelines |
| 2 | Lo mismo con un pipeline gráfico: un programa de vértices y uno de píxeles del corpus de la fase 3, dibujados a una imagen fuera de pantalla y leídos de vuelta, comparados con D3D12 (píxel a píxel donde la rasterización lo permite; con tolerancia declarada en los bordes) | Igual | Pequeño | La forma de la firma raíz en Vulkan (heaps, constantes y vistas raíz) fijada y probada |
| 3 | Esqueleto del host en Vulkan: dispositivo, colas, fences, listas, asignador, heap de descriptores, y los pases propios de la capa. Prueba: `uploads_detiled_on_the_card_are_the_ones_the_cpu_detiles` (fase 4) pasando por Vulkan con los mismos bytes | Las pruebas de dispositivo que ya existen, una a una, por los dos caminos | Medio: lo equivalente a `host.rs` de envío, `allocators.rs`, `descriptor/host.rs`, `texheap.rs`: del orden de 20.000 líneas que mirar, una parte que escribir | Nada visible aún |
| 4 | Pipelines y draws: `GraphicsState` → pipeline de Vulkan, `draw.rs`, barreras, targets. Pruebas de pipelines (fases 1, 5, 7) por los dos caminos | Igual | Grande: `pipeline/*`, `draw.rs`, `list.rs`, `barriers.rs`: unas 28.000 líneas | El número de compilación de pipelines con programas reales (los de la caché del usuario, en su PC) |
| 5 | Swap chain, present y overlay. **Primera vez que el título puede arrancar con `LARP_HOST_API=vulkan`**, hasta el menú | El título, en el PC de Linux | Medio: `planes.rs`, `overlay.rs`, `Presenter`: unas 6.000 líneas | La barra de pipelines del menú por Vulkan: arranque medido contra D3D12 |
| 6 | Espejo de la memoria, texturas en streaming, búferes reservados: entrar al mundo | El título | Grande: `shadow.rs`, `copyback.rs`, `texevents.rs`, `mips.rs`, `sparse.rs`: unas 40.000 líneas, la mayoría lógica de CPU que no cambia | Los fps en juego, comparados con las líneas `frame costs` |
| 7 | Trazado de rayos y mesh shaders | El título; las pruebas de `rt.rs` | Medio: 5.449 líneas con 110 llamadas | Paridad de imagen |
| 8 | Escaladores y generación de frames por su API de Vulkan; Anti-Lag | El título | Medio, y con el riesgo de FSR 4 por Vulkan | Paridad de funciones. Sin esto el camino Vulkan no sustituye al de hoy |

Puntos de abandono naturales: tras 0b (si el techo es bajo), tras 2 (queda
el banco de equivalencia y el número de pipelines), tras 5 (queda medido el
arranque).

## 8. No se hizo, y por qué

- **La primera pieza que dibuja (`LARP_HOST_API=vulkan`).** El encargo la
  condicionaba a tener la decisión y la sonda cerradas, y a poder
  verificarla. Se dejó para la etapa 1 por tres razones: (1) el programa
  de vértices de `pipeline/make/kept_tests.rs` pone todos los vértices en
  el mismo punto, así que dibujarlo por los dos caminos compararía dos
  imágenes vacías, que no prueba nada; (2) convertir DXIL a SPIR-V en una
  prueba que corre en el PC de Windows exige dxil-spirv allí, y la forma
  correcta de tenerlo es enlazarlo en el build (la decisión de la sección
  5), no un binario suelto; (3) la mejor primera prueba resultó ser de
  cómputo (etapa 1): compara bytes, no píxeles, y ejercita lo que de verdad
  es la costura, los enlaces.
- **La versión reducida de esa pieza** (el SPIR-V de ese programa aceptado
  por `vkCreateGraphicsPipelines` en los dos PCs y cronometrado contra la
  creación en D3D12). Se podía hacer con un SPIR-V convertido aquí y
  guardado en el repo, y no se hizo porque no habría dicho nada: un
  pipeline con un programa de vértices de cinco instrucciones y sin etapa
  de píxel se crea en un instante por cualquier camino, y lo que el usuario
  sufre son pipelines con programas reales; y que RADV acepte el SPIR-V que
  dxil-spirv saca de nuestro DXIL es lo que el PC de Linux ya hace a diario
  dentro de vkd3d-proton. El número que importa (programas reales, de la
  caché del usuario) sale en las etapas 1 y 4.
- **Elegir asignador** (VMA o `gpu-allocator`): etapa 3.
- **Usar la interoperación de vkd3d-proton** (opción C): arriba.
- **Un `trait` de host sobre `larp-gpu`**: los tipos de D3D12 están en las
  estructuras, no solo en las llamadas; una abstracción hecha antes de
  tener el segundo backend sería para un caso hipotético (regla 4).
- **Tocar `crates/larp-shader/src`**: nada; nadie retraduce por esta fase.

## 9. Sin comprobar

- Todo rendimiento: no hay ningún número de Vulkan propio contra D3D12 o
  contra vkd3d-proton.
- El reparto de la CPU del frame entre `larp` y vkd3d-proton (etapa 0b).
- Que el commit de vkd3d-proton leído (`16ff748b`) coincida con el de
  Proton Experimental del usuario (`2576c0b4`) en lo citado.
- DLSS, DLSS-G, Streamline y FSR por sus API de Vulkan: solo se comprobó
  que los SDK las traen. En particular FSR 4 por Vulkan bajo Proton.
- Que dxil-spirv se compile con MSVC dentro de `build.rs` y con `cargo-xwin`
  (se compila con GCC en GitHub para la prueba de la fase 3).
- lavapipe (Vulkan por software) para correr estas pruebas en GitHub.
- La sonda crea el dispositivo con todas las características que la tarjeta
  anuncia; no prueba que funcionen, solo que el driver las acepta.
- Una gráfica integrada o Intel: los dos PCs son AMD y NVIDIA dedicadas.
