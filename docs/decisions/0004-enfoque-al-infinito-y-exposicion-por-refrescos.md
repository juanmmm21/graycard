# 0004. Enfoque fijo al infinito y exposición en refrescos enteros

Fecha: 2026-12-26 · Estado: aceptada

## Contexto

Dos cosas estropean una foto de una pantalla: el moaré entre la rejilla de píxeles y la del sensor, y el parpadeo de la imagen y de la luz de fondo.

## Decisión

- **Enfoque:** la lente se bloquea en la posición 1.0 (infinito). A medio metro el desenfoque reparte cada píxel de la pantalla entre muchos del sensor. Además es una posición repetible, mientras que enfocar y desplazar un poco dependería de dónde acierte el autoenfoque cada vez.
- **Exposición:** la duración es siempre un múltiplo de 1/60 s, con el ISO al mínimo. Así entra un número entero de refrescos a 60 y a 120 Hz. A 144 Hz no cuadra exacto, y por eso cada medida promedia varias fotos.

## Consecuencias

- La zona medida tiene que quedar lejos del borde del parche. Con parches a pantalla completa sobra sitio.
- El CSV lleva la dispersión dentro del recorte: si hay moaré, sube, y el análisis avisa.
- La prueba de linealidad usa a propósito duraciones que no son múltiplos, así que allí el parpadeo cuenta como error.
