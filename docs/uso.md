# Guía de uso

[Volver al inicio](../README.md)

## Primer arranque

Brisa pide permiso de administrador al abrir. Si lo rechazas, funciona como monitor, sin controlar los ventiladores de la placa ni la gráfica. La primera vez usa el perfil Equilibrio. Para que solo observe, elige BIOS.

## Perfiles

| Perfil | Qué hace |
| --- | --- |
| BIOS | La placa y la tarjeta gráfica deciden la velocidad. |
| Silencio | Curva baja. La bomba sigue a cargo de la BIOS. |
| Equilibrio | Curva intermedia. La bomba sigue a cargo de la BIOS. |
| Turbo | Curva alta desde temperaturas bajas. La bomba sigue a cargo de la BIOS. |
| Máximo | Todo al 100 %, incluidas la bomba y la gráfica. |
| Mío | Tus propios ajustes. |

## Velocidad fija y curvas

- **Fija:** arrastra el aro de un ventilador, o selecciónalo y elige «Fija» en el panel inferior.
- **Curva:** selecciona un ventilador y elige «Curva». Arrastra los puntos. Doble clic agrega uno (hasta 8) y clic derecho lo quita (mínimo 2). Debajo se elige a qué temperatura reacciona: CPU, GPU, placa o la mayor entre CPU y GPU.

Cualquiera de estos cambios te pasa al perfil Mío. Si estabas en otro perfil, Mío se rellena con los valores de ese perfil y **se pierde lo que tuvieras guardado en Mío**. Para modificar tus ajustes, entra primero en Mío.

«Probar al 100 %» acelera el ventilador elegido durante 5 segundos, para saber cuál es. «Renombrar» le cambia el nombre.

## Temperaturas

Pasa el cursor por una temperatura para ver el mínimo y el máximo desde que abriste Brisa. El color es verde, amarillo o rojo según lo cerca que esté de su límite.

## Luces

La página Luces pone el mismo color en todos los dispositivos compatibles:

- **Según la temperatura:** verde, amarillo o rojo según el procesador. Los dos límites se arrastran.
- **Un color:** uno de la lista, o el tono que quieras.
- **Apagadas:** todas las luces apagadas.
- **No tocar:** cada dispositivo vuelve a lo que tengas en su programa.

Cada dispositivo se puede dejar fuera con su interruptor. Los programas de cada marca deben estar abiertos, porque Brisa les pide a ellos el cambio de color.

## Velocidad del procesador y de la gráfica

- **Procesador:** el modo de energía y el límite en GHz son ajustes de Windows, y se mantienen aunque cierres Brisa. Si usas un plan como «Alto rendimiento», elegir un modo cambia al plan Equilibrado, el único que los admite.
- **Gráfica:** el límite de potencia se mueve dentro del rango que permite la tarjeta. «Valor de fábrica» lo restaura.

## Bandeja

Al cerrar la ventana, Brisa sigue junto al reloj y mantiene las curvas y las luces. Clic izquierdo abre la ventana. Clic derecho permite cambiar de perfil o salir. Al salir, los ventiladores vuelven a la BIOS. En Ajustes puedes hacer que cerrar la ventana equivalga a salir.

«Iniciar con Windows» usa una copia propia en `C:\Program Files\Brisa`, para que ningún programa sin permisos pueda reemplazarla.

## Teclado

`Ctrl` con un número cambia de página: 1 ventiladores, 2 procesador, 3 memoria, 4 gráfica, 5 discos, 6 luces y 7 ajustes. Con un control seleccionado, las flechas cambian su valor.

## Dónde se guardan los ajustes

En `%APPDATA%\Brisa`. `config.json` guarda tus perfiles y ajustes. `guard.json` guarda el estado original de los ventiladores y solo existe mientras Brisa los controla; no lo borres con la app abierta.

## Desinstalar

1. Si los cambiaste, restaura el límite de potencia de la gráfica, y el límite y el modo del procesador.
2. En Ajustes, apaga «Iniciar con Windows». Eso borra la tarea programada.
3. Clic derecho en el icono de la bandeja, «Salir».
4. Borra el ejecutable, la carpeta `%APPDATA%\Brisa` y, como administrador, `C:\Program Files\Brisa` si existe.
5. Desinstala PawnIO en Configuración, Aplicaciones, salvo que otro programa lo use.
