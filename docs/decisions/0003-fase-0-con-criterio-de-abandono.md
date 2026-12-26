# 0003. Una fase 0 con criterio de abandono

Fecha: 2026-12-25 · Estado: aceptada

## Contexto

Todo cuelga de que la medida se repita al quitar y volver a poner el teléfono, y nadie lo ha comprobado.

## Decisión

Antes de construir el producto se hace un experimento. El proyecto se abandona si:

- recolocar el teléfono mueve el blanco más de ΔE2000 2, o
- después de corregir, las pantallas se ven igual o peor que antes.

Objetivos, puestos a ojo antes de medir: repetición por debajo de ΔE2000 1 y linealidad con menos de un 2 % de desvío.

## Consecuencias

- Las cuentas (`gc-color` y `gc-icc`) se han adelantado al experimento porque no dependen del teléfono. Que estén hechas no da por superado el criterio.
- La Fase 2 (red, guía de encuadre, secuencia automática) no empieza hasta tener las medidas.
