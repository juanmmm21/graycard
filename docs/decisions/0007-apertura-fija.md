# 0007. Apertura fija

Fecha: 2026-12-26 · Estado: aceptada

## Contexto

La cámara principal del iPhone 18 Pro y del 18 Pro Max tiene apertura variable, de f/1,48 a f/4 según la prensa. Fijar solo la duración y el ISO deja la apertura que hubiera elegido el automático: dos tomas de la misma pantalla podrían recibir distinta luz y parecer que la medida no se repite.

## Decisión

- La app pide **f/2,8** en cada ajuste de exposición, o lo más cercano que admita la lente. En los iPhone de apertura fija no cambia nada.
- **Ni más abierta:** a f/1,48 entra casi cuatro veces más luz, y una pantalla clara podría saturar incluso con un solo refresco de 1/60 s. **Ni más cerrada:** con el enfoque al infinito, el desenfoque sobre la pantalla mide lo que la abertura de la lente. Es una cuenta, sin medir: a f/2,8 son unos 2 mm, más de diez píxeles de estos monitores.
- El CSV lleva la apertura, y el análisis rechaza las tomas que no la compartan entre sí y con el patrón.

## Consecuencias

- No se corrige por el número f, porque es nominal y no dice con exactitud cuánta luz entra.
- Las palas se mueven, y puede que no vuelvan siempre al mismo sitio. La prueba de repetición lo mide junto con todo lo demás.
