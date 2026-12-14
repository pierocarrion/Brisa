# Compatibilidad

[Volver al inicio](../README.md)

## Ventiladores de la placa

Brisa habla con el chip Super I/O de la placa a través del driver PawnIO. Reconoce estos chips Nuvoton:

NCT6701D, NCT6779D, NCT6791D, NCT6792D, NCT6793D, NCT6795D, NCT6796D, NCT6797D, NCT6798D y NCT6799D.

Son comunes en placas ASUS y en algunas ASRock y MSI. Solo el NCT6701D está comprobado en un equipo real, en una placa ASUS X870. Los demás comparten el mismo mapa de registros, pero conviene probarlos con cuidado.

**Comprueba los nombres antes de bajar velocidades.** Qué conector es el del CPU, la bomba o el chasis está fijo en el código y en otra placa puede no coincidir. De ese reparto dependen los mínimos de seguridad. Usa «Probar al 100 %» en cada uno.

Los conectores sin señal de RPM no se muestran. Puedes verlos en Ajustes, «Mostrar conectores sin señal».

## Procesador

| | AMD Ryzen | Intel |
| --- | --- | --- |
| Uso, frecuencia y límite en GHz | Sí | Sí, sin probar |
| Temperatura | Sí | Desde el chip de la placa, sin probar |
| Consumo | Sí | No |
| Temperatura de los núcleos | Ryzen 3000, 5000, 7000 y 9000 | No |

## Gráfica

Tarjetas NVIDIA con su driver instalado. Con varias, se usa la primera. El punto caliente y la temperatura de la VRAM dependen del modelo. **Las gráficas AMD e Intel no se leen ni se controlan.**

## Memoria y discos

- La temperatura de la RAM se lee en módulos DDR5 con sensor SPD5118, en equipos AMD.
- La temperatura y la salud se leen en discos NVMe. En otros discos, solo la temperatura si la unidad la informa.

## Luces RGB

| Marca | Programa necesario | Dispositivos |
| --- | --- | --- |
| ASUS | Armoury Crate (Aura Sync) | Placa, gráfica, RAM y tiras ARGB que Aura reconozca |
| Logitech | G HUB | Teclados y ratones con luces |
| Corsair | iCUE, con el SDK habilitado | Los que muestre iCUE |

Razer, MSI, Gigabyte, SteelSeries y otras marcas no están incluidas. Un ratón o teclado sin luces, como es lógico, tampoco aparece.

## Convivencia con otros programas

No controles los ventiladores con dos programas a la vez: Armoury Crate, MSI Afterburner, FanControl u otro. Brisa avisa si detecta que otro programa los está moviendo. Para solo leer temperaturas no hay problema, porque respeta los mismos turnos de acceso que HWiNFO y LibreHardwareMonitor.
