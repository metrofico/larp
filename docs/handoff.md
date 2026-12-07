# Relevo: el trabajo sigue en el PC del usuario

Este archivo pasa el trabajo del fork a la sesión de Claude Code que corre en
el PC de Linux del usuario (clon `/home/joy/GTA6/Larp`). Quien lo lea es
quien programa, compila, mide y corrige a partir de ahora, con el juego y la
tarjeta delante. Léelo entero, luego `CLAUDE.md`, luego en `docs/fork.md` las
fases 11 a 17.

## Qué quiere el usuario

- **Fluidez + calidad**: 40 fps o más, estables, con imagen nítida, en sus
  dos PCs. Hoy, en Linux, ve 25-29 fps en escenas de 9.000-11.000 draws y
  33-45 con menos, a 1712x960 → 2560x1440 (FSR quality), perfil Series S.
- Responde en español, llano, corto y honesto. Si algo no se sabe, se dice.
- **Cero esfuerzo suyo**: nada de variables de entorno a mano, nada de
  abrir y cerrar el juego para cada medida. Los valores por defecto deben
  ser los correctos. Si hace falta una partida, que sea una, normal, y que
  de ella salga toda la medida.
- Quiere arreglos de fondo («no trabajes sobre la mierda»): si hay que
  rehacer una pieza o cambiar la arquitectura (menos capas, como si fuera
  nativo), se rehace. Recompilar todos los shaders es aceptable.
- Está cansado de fases que miden y no mejoran. Lo siguiente que reciba
  debe ser una mejora medida, o un «esto no se puede y por qué».

## Reglas que no se rompen

1. El fork (`origin` = `metrofico/larp`) es solo para su trabajo. **Nunca**
   se empuja a `upstream` (`gamingwithhomie/larp`), nunca un PR a ningún
   sitio; de upstream solo se trae (`tools/sync-upstream.sh`).
2. **GitHub Actions no se usa.** Se compila y se prueba en sus PCs.
3. La rama `stable-2026-12-07` no se toca.
4. Nada del juego entra en el repo (`.larp-root`): ni archivos, ni shaders
   extraídos, ni capturas con datos suyos. Su correo y su nombre no salen a
   ningún servicio.
5. Las de `CLAUDE.md`: no reinventar la rueda (y decir qué se buscó); lo
   que no se mide no se mejora (antes y después, misma escena, misma
   máquina, con interruptor `LARP_*` para A/B); pruebas al cerrar un
   bloque; sin fugas ni código que no venga a cuento; nada de memoria sobre
   drivers o SDKs: se cita código o fuente primaria.
6. **No cambiar la traducción de shaders ni nada que toque la imagen sin
   prueba numérica.** Un cambio hecho por nombres de LLVM y sin prueba (FMA
   fusionado) le dejó el pelo rubio a los personajes. Tocar
   `crates/larp-shader/src` retraduce todos los shaders: se agrupa en una
   sola vez.
7. Con el juego abierto: no matarlo, no compilar sobre el exe en uso
   (`CARGO_TARGET_DIR` aparte), no recorrer carpetas de caché enteras. Las
   escrituras fuera del clon (`~/.config/larp/linux.env`, carpetas de
   instalación) se le piden a él antes.
8. Commits: en inglés, en el estilo llano de upstream, sin nombrar ningún
   modelo salvo en el pie:

   ```
   Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>
   Claude-Session: https://claude.ai/code/session_01TuWVsQyGdfMxs9WBs5xETp
   ```

   Antes de cada push: `tools/check-windows.sh` y
   `cargo test -p larp-shader -p larp-formats -p larp-core`.

## Los dos PCs

- **Linux (este)**: CachyOS, Ryzen 7 5800X (8 núcleos, 16 hilos), RX 9060 XT
  16 GB, RADV (Mesa 26.3.1), Proton Experimental, vkd3d-proton. Clon
  `/home/joy/GTA6/Larp`; juego `/home/joy/GTA6/game_scarlett_master.exe`;
  Larp oficial 1.2.0 en `/home/joy/Documentos/LarpOficial` (solo lectura);
  configuración `~/.config/larp/linux.env`; log
  `~/.local/share/larp/play.log`. Hace falta
  `export PATH="$HOME/.cargo/bin:$PATH"`. Se compila con
  `./linux/build.sh`; el usuario lanza con los `linux/*-Play-*.sh`.
- **Windows**: portátil, Core Ultra 9 275HX, RTX 5070 Ti. Clon
  `C:\Users\joy\CodeProject\larp`, instalación `C:\Users\joy\Documents\LarpFork`
  (build antiguo: no tiene nada de las fases 9 en adelante; al actualizar
  recompila todo). Nada de las fases 12-17 se ha ejecutado allí.

## Qué hay hecho y funciona

- Tirones por pipelines: de 39,9 s a 0,9 s de esperas (Windows) y de 12,1 s
  a 0,9 s (Linux). Lista semilla dentro del build, lista guardada entre
  sesiones (fases 1, 5, 6, 7, 9).
- Linux en un comando (`linux/play.sh`), lanzadores por consola y mando.
- Al día con upstream pasado v1.2.0 (fase 9).
- Fase 12, activa: el heap gráfico alimentado se escribe directo en un
  buffer `GPU_UPLOAD` (`LARP_HEAP_FEED_DIRECT`). Medido: preparación de los
  envíos de 5,4-8,7 ms a 2,4-2,9 ms por frame. **No subió los fps.**
- Fase 15, activa: traducción con menos instrucciones, bit a bit igual
  (-28 % en los tres píxel más pesados). **No subió los fps.**
- Apagado y sin probar con el juego: `LARP_UPLOADS_DIRECT` (fase 13),
  `LARP_BARRIER_SKIP_READS`, `LARP_BARRIER_SKIP_READS_ALL`,
  `LARP_AB_CYCLE` (fase 17: alterna interruptores cada N segundos dentro
  de una partida y escribe la diferencia emparejada en el log).

## Lo que se sabe del problema de fondo (7 de diciembre)

Medido, no supuesto:

- El frame dura ≈ 21 ms + 1,5 µs por draw: 45 fps con 2.000 draws, 33 con
  6.500, 27 con 10.000.
- **La tarjeta no es el límite.** Con
  `power_dpm_force_performance_level=high` su reloj pasó de 2,0-2,2 a
  2,6-2,76 GHz, su «ocupada» bajó de 88-90 % a 78-82 %, y los fps no se
  movieron. Consume 40-58 W de 182 en `auto`. El «% busy» del log es cola
  ocupada, no trabajo. Todo lo que las fases 12-17 dijeron de «la tarjeta
  al 90 %» como cuello de botella está mal leído.
- `LARP_CARD_TIMES` no es la causa: sin ella, los mismos fps.
- Por frame, a ~10.000 draws: el proceso gasta ~323 ms de CPU (9 núcleos
  de 8 físicos), de ellos 282 ms en los 26 hilos que llaman a la capa; el
  hilo más cargado, 16,7 ms de 36. Dentro de la capa, uno de cada 8
  frames: `list state and draws` 27,6 ms en 51.000 llamadas, `other list
  calls` 57,8 ms en 18.000 llamadas, `views` 10 ms en 40.000; 85 ms
  sumados en 9 hilos. La tarjeta espera a un envío que aún no ha salido
  ~5 ms por frame («before its submission began»).
- Perfil `perf` de una sesión anterior: título 43,1 %, larp 29,8 %, kernel
  8,9 %, RADV 5,0 %, vkd3d-proton 2,3 %.
- En una escena ligera (88 draws, 60 fps): 509.000 cambios de contexto
  voluntarios en 10 s, CPU al 28 %. Muchos hilos que se duermen y
  despiertan: candidatas, la contención de cerrojos de la capa (el del
  heap alimentado se tiene 3-4,4 ms por frame sumados; el de las subidas,
  2,7 ms) y los `Sleep` del propio título.

**Hipótesis de trabajo, sin confirmar:** el frame lo limita el lado de CPU
—el coste de la capa por cada llamada de lista del título, repartido en
los hilos de grabación, y/o las esperas entre ellos— y no la tarjeta. Lo
que falta para confirmarla es un perfil con el juego en la escena pesada.

Descartado (con evidencia en `docs/fork.md`): energía de la tarjeta,
memoria lenta o `GPU_UPLOAD`, compresión de adjuntos en GFX12, texturas
dispersas, pases partidos por queries (era un fallo del contador), un
optimizador genérico de shaders (recupera 0,2 %), SPIR-V directo por sí
solo.

## Por dónde seguir

Tú sí puedes hacer lo que desde la nube no se podía: ver el juego correr.
En este orden:

1. **Perfil de CPU en la escena pesada** (una partida del usuario, sin
   relanzar): `perf record -F 999 -g -p <pid> -- sleep 20` con el juego en
   ~10.000 draws. Necesita, una vez y por él:
   `sudo sysctl kernel.perf_event_paranoid=1 kernel.yama.ptrace_scope=0`.
   Qué mirar: reparto por DSO y por hilo; símbolos de `larp.exe` más
   calientes; cuánto es kernel y si domina `futex`/`schedule` (contención)
   o no; uso por CPU lógica y hilos en estado R. Con eso se sabe si es
   coste por llamada, contención o el título.
2. **Si es coste por llamada de la capa**: las funciones calientes de
   `crates/larp-gpu/src/list/`, `draw.rs`, `descriptor/`, `tablefill.rs`.
   Los números de `tablefill` (10.884 rellenos, 87.541 entradas, 29.068
   hechas legibles por frame) y los 85 ms sumados dicen dónde empezar. Aquí
   cabe el cambio de arquitectura que pidió: no rehacer por draw lo que no
   cambió, tablas de descriptores nativas en vez de listas de ranuras.
3. **Si es contención**: qué cerrojos (`heapfeed`, `shadow` subidas, el de
   envío) y si se pueden partir por hilo o quitar.
4. **Si es el título**: decirlo claro, con el número; entonces el techo es
   el del juego en este procesador y lo que queda es no estorbarle
   (prioridades de hilos, afinidad, los `Sleep`).
5. Cada cambio: interruptor, prueba de que el resultado es el mismo, y la
   medida con `LARP_AB_CYCLE` en una partida normal (línea
   `A/B cycle so far`). Solo se le enseña al usuario lo que subió los fps.

Pendiente menor: quitar de `linux.env` las líneas temporales comentadas
cuando ya no hagan falta; el aviso `./linux/run.sh --print-env` falla
(`LARP_PRELOAD_THREADS: unbound variable`); el parón de 20 s de la fase 11
no ha vuelto a salir (si sale: guardar `play.log`, `data/stalls.log`,
`crashes.log` antes de relanzar); Windows sigue sin actualizar.
