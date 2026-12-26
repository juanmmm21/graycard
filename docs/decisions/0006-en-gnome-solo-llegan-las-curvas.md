# 0006. En GNOME, un perfil solo corrige los grises

Fecha: 2026-12-26 · Estado: aceptada

## Contexto

No se sabía si GNOME en Wayland aplica el perfil del monitor a todo el escritorio o solo sus curvas.

## Lo comprobado

En el PC, con GNOME 50.1 y Mutter 50.1:

- **Las curvas (`vcgt`) sí se aplican a todo.** Un perfil de prueba con el verde al 98 % y el azul al 96 % deja la tarjeta gráfica justo en esos valores, en los dos monitores. Al volver al perfil anterior quedan como estaban. Se repite con `lab/gnome/profile.py probe`.
- **La matriz del perfil no.** En `meta-color-device.c`, Mutter saca los colores de la pantalla del modo de color: sRGB, o los que declara el fabricante por el cable en el modo «nativo». Nunca del perfil. Esto está leído en el código, no medido.
- **Tampoco se puede poner la matriz por otro lado:** los dos monitores responden `supports-color-transform: false`.

## Decisión

En Linux la corrección para todo el escritorio son curvas: igualan blancos y grises. La matriz se escribe igualmente en el perfil, para las aplicaciones que gestionan el color por su cuenta.

## Consecuencias

- Los colores saturados de dos pantallas distintas seguirán sin coincidir en el escritorio, y hay que decirlo.
- El experimento de la Fase 0 mide lo que se puede conseguir de verdad, porque también corrige solo grises.
- Mutter registra los perfiles que aparecen en su carpeta, pero no suelta los que se borran. Por eso la herramienta nombra cada fichero por su contenido y no lo borra al deshacer.
