# Licencias de terceros

Brisa incluye dentro de `brisa.exe` los componentes de esta lista. Si compartes el ejecutable, entrega junto a él este archivo, `vendor/pawnio/COPYING` y `assets/fonts/OFL.txt`.

## Módulos de PawnIO

- Archivos: `vendor/pawnio/LpcIO.bin`, `vendor/pawnio/AMDFamily17.bin` y `vendor/pawnio/SmbusPIIX4.bin`.
- Origen: <https://github.com/namazso/PawnIO.Modules>, versión 0.2.12, sin modificar.
- Copyright de namazso y colaboradores; el titular de cada módulo figura en su código fuente.
- Licencia: GNU Lesser General Public License, versión 2.1 o posterior. Texto completo en `vendor/pawnio/COPYING`.
- Código fuente: `LpcIO.p`, `AMDFamily17.p` y `SmbusPIIX4.p`, en <https://github.com/namazso/PawnIO.Modules/tree/0.2.12>.

SHA-256 de los archivos incluidos, iguales a los de la versión oficial:

```
b3896a1cab0d808fca31fe2ebcae045d59dac690da87b17c858bb8da357eb45e  LpcIO.bin
dae74615761b78bdf064dfb3e136252ddcc6fc727d88f14738d0e5800d427a91  AMDFamily17.bin
91f9b4b1c39e3d399ce48477a89d8f6bd3e58a2241064a4daec3a1513dff56e5  SmbusPIIX4.bin
```

El driver PawnIO no viene incluido. Se instala aparte desde <https://pawnio.eu> y tiene su propia licencia.

## Fuentes Barlow

- Archivos: `Barlow-Medium.ttf`, `Barlow-SemiBold.ttf` y `BarlowSemiCondensed-SemiBold.ttf`, en `assets/fonts`.
- Copyright 2017 The Barlow Project Authors (<https://github.com/jpt/barlow>).
- Licencia: SIL Open Font License, versión 1.1. Texto completo en `assets/fonts/OFL.txt`.

## Bibliotecas de Rust

Dependencias directas declaradas en `Cargo.toml`, con la versión fijada en `Cargo.lock`:

| Biblioteca | Versión | Licencia | Origen |
| --- | --- | --- | --- |
| egui | 0.38.0 | MIT o Apache-2.0 | <https://github.com/emilk/egui> |
| egui-winit | 0.38.0 | MIT o Apache-2.0 | <https://github.com/emilk/egui/tree/main/crates/egui-winit> |
| winit | 0.30.13 | Apache-2.0 | <https://github.com/rust-windowing/winit> |
| serde | 1.0.230 | MIT o Apache-2.0 | <https://github.com/serde-rs/serde> |
| serde_json | 1.0.157 | MIT o Apache-2.0 | <https://github.com/serde-rs/json> |
| libloading | 0.9.1 | ISC | <https://github.com/nagisa/rust_libloading/> |
| windows-sys | 0.61.2 | MIT o Apache-2.0 | <https://github.com/microsoft/windows-rs> |

Donde se puede elegir, Brisa usa la licencia MIT. Los textos están al final.

Esta tabla no incluye las dependencias indirectas, que también forman parte del ejecutable. Todas las que figuran en `Cargo.lock` ofrecen una licencia permisiva (MIT, Apache-2.0, BSD, ISC, Zlib, Unlicense, 0BSD o Unicode-3.0); algunas, como `winit`, solo Apache-2.0. El ejecutable contiene además la biblioteca estándar de Rust (MIT o Apache-2.0) y el código de arranque de MinGW-w64 y GCC que agrega el enlazador. Para una distribución pública conviene generar la lista completa.

## Referencias de registros

El mapa de registros de los chips Nuvoton (`src/hw/superio.rs`) se contrastó con estos dos proyectos. Son material de consulta: el ejecutable no enlaza con ninguno de ellos.

- Driver `nct6775` del núcleo Linux, de Guenter Roeck y otros autores. Licencia GPL-2.0 o posterior. <https://github.com/torvalds/linux/blob/master/drivers/hwmon/nct6775-core.c>
- LibreHardwareMonitor. Licencia MPL-2.0. <https://github.com/LibreHardwareMonitor/LibreHardwareMonitor>

## Textos de licencia

### MIT

Se aplica a egui y egui-winit (Copyright (c) 2018-2021 Emil Ernerfeldt), windows-sys (Copyright (c) Microsoft Corporation), serde y serde_json (sus archivos de licencia no indican titular).

```
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### ISC

Se aplica a libloading.

```
Copyright © 2015, Simonas Kazlauskas

Permission to use, copy, modify, and/or distribute this software for any purpose with or without
fee is hereby granted, provided that the above copyright notice and this permission notice appear
in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH REGARD TO THIS
SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE
AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT,
NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF
THIS SOFTWARE.
```

## SDK de Corsair iCUE

No está en este repositorio: su licencia no permite redistribuirlo. `scripts/preparar.ps1` lo descarga de <https://github.com/CorsairOfficial/cue-sdk/releases/tag/v4.0.84>, y entonces queda incrustado en el ejecutable que compiles. Su uso está sujeto a la licencia de Corsair, incluida en la documentación del SDK. **No distribuyas un ejecutable compilado con él sin permiso de Corsair**; para compartir Brisa, compílala con `-SinCorsair`.

## Bibliotecas de ASUS y Logitech

No se incluyen ni se descargan: se usan las que instalan Armoury Crate y G HUB.
