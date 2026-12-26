# 0002. El MacBook como patrón

Fecha: 2026-12-25 · Estado: aceptada

## Contexto

La cámara no ve como el ojo. Hace falta traducir su RGB a XYZ, y esa traducción cambia con cada modelo de iPhone.

## Decisión

Se mide primero la pantalla del MacBook, que viene calibrada de fábrica, enseñando colores sRGB conocidos. De ahí sale una matriz de 3×3 para ese iPhone. No se usan tablas por modelo, que pedirían un laboratorio.

## Consecuencias

- La matriz solo es buena del todo para pantallas con una luz parecida a la del MacBook. Con otra retroiluminación hay metamerismo: dos blancos que el ojo ve iguales pueden dar números distintos. El resultado tiene que enseñar esa duda.
- El MacBook puede fallar como patrón, y eso no se ve desde dentro. Lo que se mide es «coherencia», no «precisión».
- Hay que apagarle True Tone, Night Shift y el brillo automático.
