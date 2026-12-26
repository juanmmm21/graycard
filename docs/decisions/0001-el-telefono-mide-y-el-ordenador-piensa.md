# 0001. El teléfono mide y el ordenador piensa

Fecha: 2026-12-25 · Estado: aceptada

## Contexto

Hay que medir con el iPhone y calcular una corrección para una pantalla conectada a un ordenador.

## Decisión

La app del iPhone solo hace fotos RAW Bayer con todo fijo, resta el negro, promedia el centro y entrega números. La matemática de color (matriz de la cámara, modelo de la pantalla, corrección y perfiles) va en Rust, en el ordenador.

## Consecuencias

- Las cuentas se prueban sin teléfono, con pantallas simuladas.
- No hay que compilar Rust para iOS.
- El teléfono no necesita saber qué parche se enseña para medir; solo lo apunta.
- Ninguna foto sale del teléfono.
