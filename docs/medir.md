# Cómo medir

Una tarde con la habitación a oscuras: algo más de una hora, casi toda de espera.

## Antes

- **iPhone** en un trípode o algo que no se mueva, a medio metro, de frente y a la altura del centro de la pantalla. A pulso no vale.
- **Pantallas** encendidas desde media hora antes, con el brillo de siempre y sin tocarlo después.
- **MacBook:** quitar True Tone, Night Shift y el brillo automático.
- **Monitores:** quitar en su menú el contraste dinámico, el brillo automático y los modos de luz azul.
- **PC:** quitar la Luz nocturna de GNOME.

## Los parches

- En el Mac: abrir `lab/patches/index.html` en Chrome o Safari.
- En el PC: `lab/patches/show.sh`, y llevar la ventana al monitor que toque.

## Cada pantalla

En la app, escribir el nombre de la pantalla. Con «Blanco fijo» en la página, apuntar el cuadro rojo al centro del círculo y quitar el círculo con la barra espaciadora. Después:

1. **MacBook** (`macbook`): «Ajustar exposición». Luego «Secuencia» en la página y, a la vez, espacio en el Mac y «Secuencia de color» en el iPhone.
2. **Primer monitor** (`asus`), con «Blanco fijo»:
   1. «Ajustar exposición».
   2. «Repetición», con colocación 1.
   3. «Linealidad».
   4. Quitar el teléfono del trípode, volver a ponerlo, colocación 2 y «Repetición».
   5. Otra vez, con colocación 3.
   6. La secuencia de color, como en el MacBook.
3. **Segundo monitor** (`samsung`): «Ajustar exposición» y la secuencia de color.

Al acabar, «Enviar todas».

## Los resultados

```bash
cargo run -p gc-lab -- repeat --reference macbook-color-1-….csv asus-repeat-*.csv
cargo run -p gc-lab -- linearity asus-linearity-1-….csv
cargo run -p gc-lab -- compare --reference macbook-color-1-….csv asus-color-1-….csv samsung-color-1-….csv
cargo run -p gc-lab -- match --reference macbook-color-1-….csv --out lab/data/perfiles asus-color-1-….csv samsung-color-1-….csv
lab/gnome/profile.py apply DP-3 lab/data/perfiles/graycard-asus.icc
lab/gnome/profile.py apply DP-5 lab/data/perfiles/graycard-samsung.icc
```

Con los perfiles puestos se repite la secuencia en los dos monitores y se vuelve a pasar `compare`. Y se miran los dos a la vez: si se ven igual o peor que antes, el proyecto se abandona, digan lo que digan los números. `lab/gnome/profile.py restore` lo deja todo como estaba.
