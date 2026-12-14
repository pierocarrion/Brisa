<p align="center">
  <img src="docs/img/brisa.png" width="96" alt="Brisa icon, a PC fan">
</p>

# Brisa: fan control and RGB sync for Windows

[Español](README.md) | **English**

Brisa is a lightweight desktop app, written in Rust, that **controls PC fan speeds**, shows **every temperature** in one place (CPU, GPU, motherboard, SSD and RAM) and **syncs RGB lighting** across brands, with one colour or following the CPU temperature. The interface is in Spanish.

![PC fan control for Windows with a temperature curve, RPM and CPU, GPU, SSD and RAM temperatures](docs/img/control-de-ventiladores.png)

## Features

- **Motherboard, CPU and GPU fans.** Drag a fan's ring to set a fixed speed, or draw a temperature curve. Presets: Silencio (quiet), Equilibrio (balanced), Turbo and Máximo (full speed).
- **All temperatures on one screen.** CPU, cores, motherboard, GPU, hot spot, VRAM, SSD and DDR5 modules.
- **RGB sync.** ASUS Aura Sync, Logitech G HUB and Corsair iCUE in one colour, or green, yellow and red by CPU temperature.
- **CPU and GPU limits.** CPU frequency cap in GHz, Windows power mode and NVIDIA power limit.
- **System monitor.** Per-thread load, memory, VRAM, disk activity and health, and the programs using the most.
- **Lightweight.** About 11 MB of RAM with the window open and 4 MB in the tray. It draws its interface without using the graphics card.
- **Private.** No internet connection, no accounts, no data collection.

| Lighting by temperature | CPU monitor |
| --- | --- |
| ![Sync keyboard, RAM, GPU and motherboard RGB lighting by CPU temperature](docs/img/luces-rgb-por-temperatura.png) | ![Windows CPU monitor with per-thread load, temperature, frequency and power](docs/img/monitor-cpu.png) |

Screenshots use sample data.

## Requirements

| To | You need |
| --- | --- |
| Run Brisa | 64-bit Windows 10 or 11 |
| Control fans | Administrator permission and the signed [PawnIO](https://pawnio.eu) driver |
| Control motherboard and CPU fans | A Nuvoton NCT677x, NCT679x or NCT6701D chip, common on ASUS boards |
| Read and control the GPU | An NVIDIA card with its driver |
| Control lighting | Armoury Crate, G HUB or iCUE, depending on the brand |

Tested mainly with ASUS X870 boards, Ryzen 7000 processors and RTX 40 cards. AMD and Intel graphics cards are not supported.

## Build

Brisa is currently built from source. With [Rust](https://rustup.rs) (GNU toolchain) and [w64devkit](https://github.com/skeeto/w64devkit/releases) installed:

```powershell
git clone https://github.com/pierocarrion/Brisa.git
cd Brisa
powershell -ExecutionPolicy Bypass -File scripts\preparar.ps1
cargo build --release
```

The executable is written to `%USERPROFILE%\.cargo\targets\fans\release\brisa.exe`.

## Hardware safety

- The CPU fan never goes below 20 %, and a liquid cooling pump never goes below 60 %.
- If the CPU passes the limit (87 °C by default), the motherboard fans Brisa controls go to 100 %.
- If the CPU temperature stops arriving, the BIOS takes the fans back.
- If Brisa crashes or is killed, a watchdog process returns the fans to the BIOS.

## Documentation

The detailed documentation is in Spanish: [user guide](docs/uso.md), [compatibility](docs/compatibilidad.md), [safety](docs/seguridad.md), [building](docs/compilar.md), [architecture](docs/arquitectura.md) and [FAQ](docs/preguntas-frecuentes.md).

If Brisa does not detect your fans, open an [issue](https://github.com/pierocarrion/Brisa/issues) with your motherboard model and the output of `brisa.exe --diag report.txt`, which only reads. Check the file before posting it: it lists your hardware and the programs using the most memory.

## Licences

Third-party components and their licences are listed in [LICENCIAS-TERCEROS.md](LICENCIAS-TERCEROS.md). Brisa is not affiliated with ASUS, Corsair, Logitech, NVIDIA or AMD. It comes with no warranty; use it at your own risk.
