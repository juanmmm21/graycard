# 0005. El análisis del laboratorio, en Rust

Fecha: 2026-12-26 · Estado: aceptada

## Contexto

El diseño ponía `lab/` en Python y de usar y tirar. Pero corregir los grises exige la matriz de la cámara, el modelo de la pantalla y ΔE2000: justo lo que hace `gc-color`.

## Decisión

`lab/` es un programa pequeño de Rust que usa `gc-color` y `gc-icc`. En Python queda solo lo que habla con GNOME por D-Bus.

## Consecuencias

- No hay dos copias de las mismas fórmulas que puedan no coincidir.
- El experimento prueba de paso el código que usaría el producto.
- Si el proyecto se abandona, se pierde algo más de trabajo que con un script.
