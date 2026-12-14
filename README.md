<p align="center">
  <img src="docs/img/brisa.png" width="96" alt="Icono de Brisa, un ventilador de PC">
</p>

# Brisa: control de ventiladores y luces RGB para Windows

**Español** | [English](README.en.md)

Brisa es una aplicación de escritorio ligera, escrita en Rust, para **controlar la velocidad de los ventiladores del PC**, ver **todas las temperaturas** (CPU, GPU, placa, SSD y RAM) y **sincronizar las luces RGB** de varias marcas con un solo color o según la temperatura del procesador.

![Control de ventiladores del PC en Windows con curva de temperatura, RPM y temperaturas de CPU, GPU, SSD y RAM](docs/img/control-de-ventiladores.png)

## Qué hace

- **Ventiladores de la placa, del CPU y de la gráfica.** Arrastra el aro de un ventilador para fijar su velocidad o dibuja una curva según la temperatura. Hay perfiles listos: Silencio, Equilibrio, Turbo y Máximo.
- **Temperaturas en una sola pantalla.** CPU, núcleos, placa base, gráfica, punto caliente, VRAM, SSD y módulos de RAM DDR5.
- **Luces RGB sincronizadas.** ASUS Aura Sync, Logitech G HUB y Corsair iCUE con el mismo color, o en verde, amarillo y rojo según la temperatura del procesador.
- **Velocidad del procesador y de la gráfica.** Límite de frecuencia del CPU en GHz, modo de energía de Windows y límite de potencia de la tarjeta NVIDIA.
- **Monitor del sistema.** Uso por hilo, memoria, VRAM, actividad y salud de los discos, y qué programas consumen más.
- **Ligera.** Unos 11 MB de RAM con la ventana abierta y 4 MB en la bandeja. Dibuja su interfaz sin usar la tarjeta gráfica.
- **Privada.** No se conecta a internet, no tiene cuentas y no recoge datos.

| Luces según la temperatura | Monitor del procesador |
| --- | --- |
| ![Sincronizar luces RGB de teclado, RAM, gráfica y placa según la temperatura del CPU](docs/img/luces-rgb-por-temperatura.png) | ![Monitor de CPU en Windows con uso por hilo, temperatura, frecuencia y consumo](docs/img/monitor-cpu.png) |

Las capturas usan datos de ejemplo.

## Requisitos

| Para | Hace falta |
| --- | --- |
| Abrir Brisa | Windows 10 u 11 de 64 bits |
| Controlar ventiladores | Permiso de administrador y el driver firmado [PawnIO](https://pawnio.eu) |
| Ventiladores de la placa y del CPU | Un chip Nuvoton NCT677x o NCT679x, o NCT6701D, habituales en placas ASUS |
| Gráfica | Una tarjeta NVIDIA con su driver |
| Luces | Armoury Crate, G HUB o iCUE, según la marca |

Se ha probado sobre todo con placas ASUS X870, procesadores Ryzen 7000 y gráficas RTX 40. La lista completa, y lo que no funciona, está en [compatibilidad](docs/compatibilidad.md).

## Instalación

Por ahora Brisa se compila desde el código. Con [Rust](https://rustup.rs) y [w64devkit](https://github.com/skeeto/w64devkit/releases) instalados:

```powershell
git clone https://github.com/pierocarrion/Brisa.git
cd Brisa
powershell -ExecutionPolicy Bypass -File scripts\preparar.ps1
cargo build --release
```

El ejecutable queda en `%USERPROFILE%\.cargo\targets\fans\release\brisa.exe`. La guía paso a paso está en [compilar Brisa](docs/compilar.md).

## Seguridad de tu equipo

Controlar ventiladores puede dañar un PC si se hace mal. Estas son las protecciones de Brisa:

- El ventilador del CPU nunca baja del 20 % y la bomba de refrigeración líquida nunca baja del 60 %.
- Si el procesador supera el límite (87 °C de fábrica), los ventiladores de la placa que controla Brisa suben al 100 %.
- Si la temperatura del CPU deja de llegar, la BIOS recupera el control.
- Si Brisa falla o se cierra de golpe, un proceso vigilante devuelve los ventiladores a la BIOS.

Cómo funciona cada una, y sus límites, en [seguridad](docs/seguridad.md).

## Documentación

- [Guía de uso](docs/uso.md): perfiles, curvas, luces, bandeja y desinstalación.
- [Compatibilidad](docs/compatibilidad.md): chips, marcas y lo que no está soportado.
- [Seguridad](docs/seguridad.md): protecciones de temperatura y permisos.
- [Compilar](docs/compilar.md): herramientas, pruebas y modo de demostración.
- [Arquitectura](docs/arquitectura.md): cómo está hecho por dentro.
- [Preguntas frecuentes](docs/preguntas-frecuentes.md)

## Colaborar

Los informes de compatibilidad son lo que más ayuda. Si Brisa no detecta tus ventiladores, abre una [incidencia](https://github.com/pierocarrion/Brisa/issues) con el modelo de tu placa y el resultado de `brisa.exe --diag informe.txt`, que solo lee y no cambia nada. Revisa el archivo antes de publicarlo: incluye el modelo de tu hardware, tus unidades y los programas que más memoria usan.

## Licencias

Los componentes de terceros y sus licencias están en [LICENCIAS-TERCEROS.md](LICENCIAS-TERCEROS.md). Brisa no está afiliada a ASUS, Corsair, Logitech, NVIDIA ni AMD; sus marcas pertenecen a sus dueños.

Este programa se ofrece sin garantía. Úsalo bajo tu responsabilidad.
