# Preguntas frecuentes

[Volver al inicio](../README.md)

## ¿Cómo controlo la velocidad de los ventiladores de mi PC en Windows?

Instala [PawnIO](https://pawnio.eu), abre Brisa como administrador y arrastra el aro del ventilador que quieras cambiar. Para que reaccione solo, elige «Curva» y mueve los puntos.

## ¿Por qué no aparece uno de mis ventiladores?

Suele ser que el conector no recibe la señal de RPM, algo normal en ventiladores conectados a un hub. Activa «Mostrar conectores sin señal» en Ajustes. Si no aparece ninguno, puede que el chip de tu placa no sea [compatible](compatibilidad.md).

## ¿Por qué los ventiladores de la gráfica están a 0 RPM?

Muchas tarjetas los detienen cuando están frías. Por debajo del mínimo que admite la tarjeta, normalmente el 30 %, Brisa le devuelve el control para que pueda hacerlo.

## ¿Puedo cambiar la velocidad de la bomba de una refrigeración líquida?

Sí, pero los perfiles normales la dejan a cargo de la BIOS, que es lo recomendable. Si la fijas tú, Brisa no la deja bajar del 60 %.

## ¿Brisa hace overclock?

No. Solo limita la frecuencia del procesador y la potencia de la gráfica dentro de los rangos que permiten Windows y la tarjeta.

## ¿Cómo sincronizo las luces RGB de marcas distintas?

Deja abiertos Armoury Crate, G HUB o iCUE, según lo que tengas, y elige un modo en la página Luces. Brisa pone el mismo color en todos los dispositivos compatibles.

## ¿Por qué iCUE no cambia de color?

iCUE debe permitir que otros programas manejen las luces: en iCUE, Ajustes, habilita el SDK. Después pulsa «Buscar de nuevo» en la página Luces.

## ¿Por qué hay varios procesos de Brisa?

Uno es la aplicación, otro vigila para devolver los ventiladores a la BIOS si algo falla, y el tercero maneja las luces. Ver [arquitectura](arquitectura.md).

## ¿Cuánto consume?

Medido en un procesador de 8 núcleos, con los tres procesos: unos 11 MB de RAM y un 2 % de un núcleo con la ventana abierta, y 4 MB y menos del 1 % de un núcleo en la bandeja. Sube a un 4 % mientras se ven girar los ventiladores. En Ajustes puedes ver el consumo del momento.

## ¿Funciona junto a HWiNFO o LibreHardwareMonitor?

Sí, para leer temperaturas. Lo que no debes hacer es controlar los ventiladores con dos programas a la vez.

## ¿Necesita internet?

No. Brisa no se conecta a ningún sitio.
