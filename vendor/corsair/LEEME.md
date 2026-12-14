Aquí va `iCUESDK.x64_2019.dll`, el SDK oficial de Corsair iCUE. No está en el repositorio porque su
licencia no permite redistribuirlo. `scripts/preparar.ps1` lo descarga de
<https://github.com/CorsairOfficial/cue-sdk/releases/tag/v4.0.84> y comprueba su hash y su firma.

Sin este archivo Brisa compila y funciona, pero no controla luces Corsair.
