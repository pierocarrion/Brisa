# Arquitectura

[Volver al inicio](../README.md)

## Procesos

Brisa es un solo ejecutable que se lanza hasta tres veces:

| Proceso | Argumento | Función |
| --- | --- | --- |
| Principal | | Mide, controla los ventiladores y muestra la ventana y la bandeja. |
| Vigilante | `--watchdog <pid>` | Duerme hasta que el principal termina. Si no se cerró bien, devuelve los ventiladores a la BIOS. |
| Luces | `--lights` | Habla con las bibliotecas de ASUS, Logitech y Corsair. Recibe órdenes por la entrada estándar. |

Separar las luces protege el control de los ventiladores: un fallo en una biblioteca ajena solo tumba ese proceso, que se vuelve a lanzar.

## Hilos del proceso principal

- **Motor** (`engine.rs`). Una vez por segundo lee los sensores, calcula la velocidad de cada ventilador y la aplica. Es el único que escribe en el hardware.
- **Discos y RAM** (`slow.rs`). Lecturas que pueden tardar. Solo trabaja con la ventana abierta.
- **Luces** (`lights/mod.rs`). Decide el color y cuida del proceso de luces.
- **Bandeja** (`win.rs`). Icono, menú y avisos de apagado.
- **Interfaz** (`ui/`). Vive en el hilo principal y solo existe mientras la ventana está abierta.

El motor publica una foto completa del estado (`Snapshot`). La interfaz la lee y edita la configuración (`Config`); nunca toca el hardware.

## Del sensor al ventilador

1. La temperatura se suaviza: sube rápido y baja despacio, para que el sonido no oscile.
2. La curva da una velocidad, que respeta el mínimo de cada tipo de ventilador.
3. La velocidad cambia como mucho un 12 % por segundo al subir y un 4 % al bajar.
4. Se escribe en el chip y se vuelve a leer para confirmarlo.
5. Si en la siguiente lectura el chip tiene otro valor, se reescribe y se cuenta como conflicto.

## Dibujo de la interfaz

La interfaz usa [egui](https://github.com/emilk/egui), pero no OpenGL. `ui/raster.rs` dibuja los triángulos con el procesador. La ventana se divide en casillas de 64 × 32 píxeles, se calcula una huella de lo que cae en cada una y solo se repintan las que cambiaron. Evita cargar el driver gráfico, que ocupaba más de 70 MB, y no despierta a la tarjeta.

## Mapa del código

| Ruta | Contenido |
| --- | --- |
| `src/main.rs` | Arranque, instancia única y ciclo de vida. |
| `src/engine.rs` | Motor de medición y control. |
| `src/guard.rs` | Estado original de los ventiladores y vigilante. |
| `src/config.rs` | Perfiles, curvas y ajustes. |
| `src/hw/` | Acceso al hardware: chip de la placa, CPU, GPU, RAM, discos y energía. |
| `src/lights/` | Luces por marca y coordinación. |
| `src/ui/` | Ventana, pintor, controles y páginas. |
| `vendor/pawnio/` | Módulos oficiales firmados de PawnIO. |

## Detalles que costó encontrar

- El SDK de Aura devuelve cero dispositivos, sin error, si COM no está en modo multihilo.
- Los servicios de ASUS usan el chip de ventiladores sin respetar el mutex del bus ISA que comparten las demás herramientas. La detección comprueba cada intento con una lectura real y reintenta.
- Los modos de energía de Windows 11 solo actúan sobre el plan Equilibrado. Con otro plan se guardan, pero se ignoran.
- Consultar las RPM y el límite de potencia con NVML puede tardar varios milisegundos; la temperatura, centésimas.
