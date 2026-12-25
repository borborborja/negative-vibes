## Negative Vibes para Linux

Descarga **negative-vibes.flatpak** para escanear con SANE. El paquete estándar usa el identificador de la aplicación original. Si ya está instalada, esta compilación la actualiza y comparte sus preferencias. Cierra la aplicación antes de actualizar y conserva una copia de los carretes importantes.

```sh
flatpak remote-add --if-not-exists --user flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user negative-vibes.flatpak
flatpak run io.github.cschalle.NegativeVibes
```

El archivo `SHA256SUMS` permite comprobar la descarga con `sha256sum --ignore-missing -c SHA256SUMS`.

### QuickScan e IntelliScan

En **Preferencias → Botones** puedes probar los botones sin escanear, elegir el tiempo entre pulsaciones y asignar un perfil a cada gesto. Para escanear, cierra las preferencias y mantén activa la ventana principal.

| Botón | Una pulsación | Dos pulsaciones |
| --- | --- | --- |
| QuickScan | Escaneo final con los ajustes del carrete | Vista previa |
| IntelliScan | Negativo en color con IR si está disponible | Negativo en blanco y negro sin IR |

Cada gesto ejecuta una sola acción. El escaneo final completa la vista previa y respeta su recorte. Si la foto ya está escaneada, añade un fotograma al mismo carrete. En el OpticFilm, avanza la tira a mano cuando aparezca el aviso.

### Novedades de la versión 0.4.0

- Al avanzar la tira, pulsa **Escaneo final** o **Ctrl+Intro** para capturar todo el siguiente fotograma directamente a la resolución indicada. **+ IR** indica que se incluye el infrarrojo. Respeta las opciones de procesado y exportación del carrete.
- Elige **Solo vista previa** si necesitas comprobar o ajustar el encuadre antes de escanear.
- Activa **Preferencias → Escaneo → Giro automático** para orientar fotos al escanearlas o importarlas. Funciona en tu equipo, sin IA. Busca rasgos de la cara y el cielo. Si hay dudas, conserva el giro actual.
- El botón derecho permite **Girar automáticamente** las fotos seleccionadas. **Ctrl+Z** deshace la operación. El TIFF original queda intacto.

### También disponible desde la versión 0.3.0

- Usa **Antes**, **Después** y **Máscara** debajo de la foto. **Ctrl+B** alterna la vista sin cambiar lo que se exportará. Desmarca **Aplicar corrección IR** para conservar la foto sin limpiar.
- En **Preferencias → Escaneo** puedes dejar la captura infrarroja activada y comenzar los nuevos carretes sin corrección automática.
- **Ctrl+E** permite guardar ambas versiones, el TIFF original con sus canales y una máscara PNG independiente. Solo el archivo principal se envía a los servicios que actives.
- **Foto y máscara para retoque (16 bits)** guarda un TIFF revelado sin limpiar y una máscara en blanco y negro para trabajar en otro editor. Los dos archivos se quedan en tu equipo.
- Abre **Preferencias → Immich** para configurar el servidor y las credenciales. Si eliges recordar el acceso, la clave API o el token de sesión se guarda en el depósito de claves del sistema.

### Otros controles

- **Ctrl+N** guarda el carrete actual y abre uno vacío con el nombre que elijas.
- **Ctrl o Mayús + clic** selecciona varios fotogramas. El botón derecho abre las acciones de edición y exportación. Puedes editar los anteriores mientras capturas el siguiente.
- **Ctrl+I** abre los metadatos del carrete y de la selección. Admite fecha parcial, descripción, escáner, lugar y coordenadas. Si la selección mezcla permisos, puedes conservar la decisión de cada foto o aplicar una opción común. Al exportar puedes excluir todas las ubicaciones.
- En **Immich** puedes conectar con correo y contraseña, clave API o token de sesión, elegir o crear un álbum y editar su nombre y descripción. Activa el envío en **Exportar**.
- En **Preferencias** puedes elegir castellano, català, inglés o el idioma del sistema. Reinicia para aplicar el cambio.
- En el OpticFilm 8200i original, la segunda pasada con Genesys usa el modo RGB para recuperar el canal infrarrojo. La marca **IR** en la lista de fotogramas confirma que se guardó. El programa alinea las dos pasadas mediante las motas compartidas. El infrarrojo se usa con negativos en color. Para los demás tipos de película puedes elegir la detección por software.

El paquete opcional `negative-vibes-portal.flatpak` es experimental y requiere el [portal de escáner](https://github.com/cschalle/flatpak-scanner-portal).
