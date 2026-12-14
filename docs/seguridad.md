# Seguridad

[Volver al inicio](../README.md)

## Protecciones de temperatura

- **Mínimos.** Cuando los controla Brisa, los ventiladores de CPU no bajan del 20 % y la bomba no baja del 60 %.
- **Límite de temperatura.** Si el CPU pasa de 87 °C (ajustable entre 70 y 88) durante 2 segundos, los ventiladores de la placa que controla Brisa suben al 100 % hasta que baje 7 °C. La gráfica tiene su propio límite, a 84 °C. No afecta a los ventiladores en modo BIOS.
- **Sensor perdido.** Si la temperatura del CPU deja de llegar durante 4 segundos, la BIOS recupera los ventiladores de la placa, salvo los fijados al 100 %.
- **Curvas.** El editor no deja que una curva baje la velocidad al subir la temperatura.

## Si Brisa falla

Antes del primer cambio, Brisa guarda el estado original de cada ventilador y lanza un segundo proceso que vigila al primero. Si Brisa se cierra de golpe, ese proceso devuelve los ventiladores a la BIOS. Si no hay forma de guardar el estado original, Brisa no toca nada.

Al salir con normalidad, apagar el equipo o cerrar sesión, los ventiladores también vuelven a la BIOS.

**Límites de esta protección.** Si alguien cierra a la fuerza los dos procesos a la vez, los ventiladores se quedan en su última velocidad hasta abrir Brisa de nuevo, que los repara, o reiniciar. El comportamiento al suspender y reanudar el equipo está previsto en el código, pero no se ha probado.

## Permisos

- **Administrador.** Windows lo exige para cambiar la velocidad de los ventiladores. Sin él, Brisa solo observa.
- **PawnIO.** Es un driver firmado y de código abierto, compatible con el aislamiento del núcleo de Windows. Brisa solo carga los módulos oficiales incluidos en `vendor/pawnio`, y cada uno limita qué operaciones se pueden hacer.
- **Inicio con Windows.** La tarea programada corre con permisos, así que apunta a una copia en `C:\Program Files`, donde solo un administrador puede escribir.
- **Bibliotecas de luces.** Las de ASUS, Logitech y Corsair corren en un proceso aparte. Si una falla, el control de los ventiladores no se ve afectado.

## Privacidad

Brisa no se conecta a internet y no envía nada. Para las luces habla con los programas de cada marca dentro del mismo equipo. Los ajustes se guardan en `%APPDATA%\Brisa`.

El informe de `--diag` contiene el modelo de tu hardware, tus unidades y los seis programas que más memoria usan. Revísalo antes de compartirlo.

## Informar de un problema de seguridad

Usa la opción «Report a vulnerability» en la pestaña Security del repositorio, si está disponible, o abre una incidencia sin detalles y pide un contacto privado.
