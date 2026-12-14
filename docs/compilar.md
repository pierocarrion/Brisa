# Compilar Brisa

[Volver al inicio](../README.md)

Hacen falta Rust 1.95 o posterior en su versión **GNU** (no la MSVC) y w64devkit, que aporta `dlltool` para enlazar y `windres` para incrustar el icono. No se necesita Visual Studio.

## 1. Instalar las herramientas

```powershell
winget install Rustlang.Rustup
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal
rustup default stable-x86_64-pc-windows-gnu
```

Descarga `w64devkit-x64-….7z.exe` de [sus versiones](https://github.com/skeeto/w64devkit/releases), ábrelo y extráelo en `%LOCALAPPDATA%\Programs`. Esto debe responder `True`:

```powershell
Test-Path "$env:LOCALAPPDATA\Programs\w64devkit\bin\windres.exe"
```

Si lo pones en otra carpeta, define la variable `W64DEVKIT` con su ruta.

## 2. Preparar el proyecto

```powershell
git clone https://github.com/pierocarrion/Brisa.git
cd Brisa
powershell -ExecutionPolicy Bypass -File scripts\preparar.ps1
```

El script crea `.cargo\config.toml` con las rutas de tu equipo y descarga el SDK de iCUE del repositorio oficial de Corsair, comprobando su hash y su firma. Ese SDK no está incluido aquí porque su licencia no permite redistribuirlo. Con `-SinCorsair` se omite: Brisa compila igual, sin luces Corsair.

## 3. Compilar

```powershell
cargo build --release
```

El resultado queda en `%USERPROFILE%\.cargo\targets\fans\release\brisa.exe`, fuera del proyecto para que OneDrive no sincronice cientos de MB. Sal de Brisa antes de compilar si la tienes abierta desde esa carpeta.

Si `windres` falla, la compilación termina con un aviso, pero sin icono ni manifiesto.

## Pruebas

```powershell
cargo test
```

Cuatro pruebas tocan el equipo de verdad y no corren por defecto:

| Prueba | Qué hace |
| --- | --- |
| `detection` | Busca el chip de ventiladores 60 veces. Necesita administrador y PawnIO. |
| `autostart` | Crea y borra la tarea de inicio. Necesita administrador. |
| `power` | Cambia unos segundos el plan de energía y lo restaura. |
| `aura` | Enumera los dispositivos de Aura Sync. |

Se lanzan por nombre, por ejemplo `cargo test power -- --ignored --nocapture`.

## Copia de pruebas y demostración

El perfil `prueba` está optimizado como el final, pero admite dos opciones más:

```powershell
cargo build --profile prueba
& "$env:USERPROFILE\.cargo\targets\fans\prueba\brisa.exe" --prueba --no-admin
& "$env:USERPROFILE\.cargo\targets\fans\prueba\brisa.exe" --prueba --no-admin --demo
```

- `--prueba` abre una copia que convive con la Brisa en uso y no toca las luces.
- `--demo` muestra datos inventados. Así se hicieron las capturas de esta documentación.

Las dos comparten `%APPDATA%\Brisa` con la versión normal. Para no mezclar ajustes, cambia antes la variable `APPDATA` de esa terminal.

## Opciones de línea de comandos

| Opción | Efecto |
| --- | --- |
| `--hidden` | Arranca en la bandeja. |
| `--page <nombre>` | Abre una página: `ventiladores`, `procesador`, `memoria`, `grafica`, `discos`, `luces` o `ajustes`. |
| `--no-admin` | No pide permiso de administrador: solo monitor. |
| `--diag <archivo>` | Escribe un informe de lo que detecta, sin cambiar la velocidad de nada. |
