# Negative Vibes

**[Descargar el Flatpak](https://github.com/borborborja/negative-vibes/releases/latest/download/negative-vibes.flatpak) · [Versiones y sumas de comprobación](https://github.com/borborborja/negative-vibes/releases) · [SilverFast, VueScan y 15 propuestas](docs/PLAN-MEJORAS.md)**

Esta bifurcación de [Negative Vibes de Christian Schaller](https://github.com/cschalle/negative-vibes) incluye interfaz y ayuda en castellano, català e inglés. El paquete estándar mantiene el identificador original. Actualiza la instalación existente y usa los mismos ajustes. Cierra la aplicación antes de actualizar y guarda una copia de los carretes importantes.

## Trabajar con un carrete

1. **Ctrl+N** pide el nombre y guarda el carrete abierto antes de crear otro vacío. El lápiz cambia el nombre sin mover los archivos. Con **Ctrl+O** elige la carpeta `.nvroll` que quieras recuperar, normalmente en `Imágenes/Negative Vibes`.
2. Elige la película y pulsa **Vista previa**. Marca el encuadre y pulsa **Escanear**. Puedes editar fotos anteriores mientras se captura la siguiente. En el OpticFilm, espera al aviso para avanzar la tira a mano.
3. En la columna izquierda, usa **Ctrl+clic** para fotos sueltas o **Mayús+clic** para un intervalo. Con el botón derecho puedes girar, duplicar, copiar o pegar ajustes, editar los metadatos y exportar. Los giros de **Ctrl+←** y **Ctrl+→** afectan a la selección. Los pinceles solo afectan a la imagen visible.
4. Abre **Metadatos** con **Ctrl+I** y revisa **Aplicar a**. Admite un año, año y mes, fecha completa, descripción, escáner, lugar y coordenadas. Las fechas parciales se guardan en XMP. Para compartir el lugar, activa **Incluir ubicación al exportar**. Puedes ocultar todas las ubicaciones de una exportación sin cambiar el carrete.
5. Configura el servidor y las credenciales en **Preferencias → Immich** (**Ctrl+,**). Si activas **Recordar esta sesión**, el depósito de claves del sistema guarda la clave API o el token. Con **Ctrl+E** eliges las fotos y activas el envío para esa exportación.

### Pasar al siguiente negativo

Cuando aparezca el aviso, avanza la tira y pulsa **Escaneo final** o **Ctrl+Intro**. Se captura el fotograma completo a la resolución indicada, sin pasar antes por la vista previa. **+ IR** indica que también se capturará el infrarrojo. Mantén la tira quieta hasta que termine. El revelado y la exportación automática siguen los ajustes del carrete.

Para comprobar el encuadre antes de escanear, elige **Solo vista previa** y ajusta el rectángulo. El escaneo final respetará ese recorte.

### QuickScan e IntelliScan

Abre **Botones del escáner…** en el menú principal o **Preferencias → Botones**. En esa pantalla puedes probar los botones sin mover el escáner. Cada fila permite elegir una acción, personalizar la captura, copiar los ajustes del carrete o aplicar un perfil guardado.

| Botón | Pulsación simple | Pulsación doble |
| --- | --- | --- |
| QuickScan | Escaneo final con los ajustes del carrete | Vista previa |
| IntelliScan | Negativo en color con IR si está disponible | Negativo en B/N sin IR |

Cierra Preferencias y mantén activa la ventana principal para escanear. Para una doble, pulsa y suelta dos veces el mismo botón. El tiempo inicial es de 500 ms. Cada gesto ejecuta una sola acción. El escaneo final completa la vista previa activa o crea otro fotograma si la foto ya está escaneada. El perfil se aplica solo a esa foto. Con el OpticFilm, avanza la tira a mano cuando se indique.

### Girar las fotos automáticamente

Activa **Preferencias → Escaneo → Giro automático** para los primeros escaneos definitivos y las importaciones. Viene desactivado. El programa compara las cuatro orientaciones en tu equipo, sin IA. Busca el contraste de los ojos, la nariz y la boca, y en exteriores también el cielo y el horizonte. Si las señales son débiles o se contradicen, deja la foto como está.

Para probarlo con fotos ya guardadas, selecciónalas y elige **Girar automáticamente** con el botón derecho. **Ctrl+Z** deshace el giro. Al girar una selección, deshaz antes de cambiarla. El giro se aplica a la foto revelada y a la máscara. El TIFF original se conserva tal como se capturó.

### Comparar la limpieza de polvo

Para un negativo en color, activa **Capturar infrarrojos** antes del escaneo definitivo. La marca **IR** junto al fotograma confirma que se guardó el canal. Para negativos en blanco y negro, diapositivas o fotos sin canal IR, puedes elegir la detección por software en **Detalle**.

Debajo de la foto, usa **Antes** y **Después** o pulsa **Ctrl+B** para comparar con el mismo zoom. **Máscara** muestra dónde se repararía el polvo. Para conservar la imagen revelada sin limpiar, desmarca **Aplicar corrección IR**. Puedes volver a marcarla o deshacer el cambio con **Ctrl+Z**.

Para empezar así en los carretes nuevos, ve a **Preferencias → Escaneo**, deja activo **Capturar infrarrojos** y desactiva **Aplicar corrección IR**. Si ya se había exportado una foto automáticamente, vuelve a exportarla para obtener la versión elegida.

En **Exportar → Limpieza de polvo y originales** puedes elegir estos archivos para el lote actual.

| Opción | Resultado |
|---|---|
| Según la edición | Aplica la decisión guardada en cada fotograma. |
| Antes o Después | Exporta la foto revelada sin limpieza o con ella. Conserva los demás ajustes. |
| Ambas versiones | Guarda la foto corregida y otra sin limpiar con el sufijo `-before`. |
| Guardar escaneo original | Copia el TIFF del carrete sin modificar, con los bordes y el canal IR si existe, en `-original.tif`. |
| Guardar máscara de polvo | Crea `-mask.png` incluso con la limpieza desactivada. El blanco marca las zonas de reparación. |

Solo la foto principal se envía a Immich o Google Fotos si activas el envío. El DNG se guarda sin revelar. Las fotos sin detección de polvo se exportan sin máscara ni segunda versión.

Para retocar la foto en otro programa, activa **Foto y máscara para retoque (16 bits)**. Obtendrás una carpeta local con un TIFF revelado sin limpieza a tamaño completo y un PNG en blanco y negro con las mismas dimensiones. Esta opción mantiene los ajustes habituales de exportación y no envía archivos.

![Máscara de polvo sobre un negativo de prueba y controles para comparar y elegir la corrección](screenshots/mascara-ir-es.png)

[Opciones de exportación](screenshots/exportar-ir-es.png) · [Credenciales de Immich](screenshots/immich-es.png)

**En català** obre **Preferències** i tria **Català** a l’apartat d’idioma. Reinicia l’aplicació. Amb **Ctrl+N** pots anomenar un rodet nou. Amb **Ctrl+I** pots editar les metadades i decidir si vols incloure la ubicació. Prem **Ctrl+B** per comparar la neteja i desmarca **Aplica la correcció IR** si vols conservar la foto sense netejar. Amb **Ctrl+E** pots desar totes dues versions, l’original i la màscara. Configura el compte a **Preferències → Immich**. Prem **F1** per consultar el manual.

![Edició conjunta de dues captures de prova amb el rodet i l’histograma visibles](screenshots/seleccio-ca.png)

*Vista de prueba con dos capturas de la misma foto incluidas en el repositorio y un selector de escáner simulado.*

## English

A GNOME application for scanning colour and black-and-white negatives and slides on
any film-capable scanner that [SANE](http://www.sane-project.org/) supports.

The scan is kept exactly as the scanner delivered it (16-bit, linear, with the infrared
plane when the scanner has one). Everything else is a stack of settings applied on top, so
you can change your mind about the look at any time and export again.

Infrared capture and processing are available for colour negatives. Choose software detection explicitly for other film types. Press **Ctrl+B** to compare dust removal at the same zoom or choose **Mask** to inspect the repair areas. Clear **Apply IR correction** to keep an uncorrected picture. Under **Preferences → Scanning**, the same switch sets the default for new rolls independently of infrared capture. **Export** can save both developed versions, the full original TIFF and a separate grayscale mask. Only the main output is eligible for upload. **Photo and dust mask** saves a separate local pair for retouching, with a full-size, 16-bit TIFF and a matching binary PNG.

## Scanner support

The standard Flatpak includes both the [dedicated GL128 backend](https://github.com/cschalle/OpticFilm8200i-sane) and Genesys. **Choose Scanner** lists the reported resolutions and infrared capability. On a manual holder, advance the film only when prompted.

- Original Plustek OpticFilm 8200i (USB `07b3:130d`). Genesys can expose two transparency sources. The GL845 needs RGB mode on the separate infrared source. Negative Vibes verifies the source, reapplies resolution, depth and crop, and extracts the middle CCD line. The [scanner test](https://github.com/borborborja/negative-vibes/commit/b89d026) recorded two 16-bit passes of 10,288 × 7,086 pixels at 7200 dpi. Alignment uses dust marks shared by the two passes.
- Newer revision (USB `07b3:1825`). The existing `plustek8200i` driver delivers colour and infrared as successive frames. Where both backends claim the same USB address the dedicated backend takes precedence.
- Other SANE devices use their advertised options and `data/devices.toml`. Software dust removal is available without an infrared channel.

## Earlier screenshots

![The main window on first start: film type in the header bar and as toggles, with the Scan a Roll guide docked on the right](screenshots/main_screen_on_opening.png)

*First start. Film type is one click away in the header bar (and as toggles on the empty
page), and the Scan a Roll guide sits beside the picture instead of in a window of its own.*

![A scanned colour negative developed into a positive in the main window](screenshots/previewofphoto.png)

*A colour negative previewed and converted to a positive, with the tools for frame, film base,
black, grey and white points, dust protection and healing along the bottom.*

![The page shown when no scanner has been allowed yet, leading with Choose Scanner](screenshots/choose-scanner.png)

*With the scanner portal the application sees only the scanners you have allowed, so an empty
list means "none chosen yet" and the page leads with Choose Scanner… Opening raw scans and rolls
is offered below it, because neither needs a scanner.*

<p align="center">
  <img src="screenshots/calibrate-it8.png" alt="The IT8 calibration dialog after building a profile: the scan of the target, its batch code, and the result" width="48%">
</p>

*Calibrating the scanner with an IT8 slide: the scan of the slide in the scanner, the batch code
read off it and typed in, and the result ("A good fit", average error 2.8 ΔE). See
[Calibrating the scanner](#calibrating-the-scanner-it8).*

<p>
  <img src="screenshots/preferences.png" alt="Preferences, General page" width="32%">
  <img src="screenshots/preferences-outputformat1.png" alt="Preferences, Output page with TIFF selected" width="32%">
  <img src="screenshots/preferences-outputformat2.png" alt="Preferences, Output page with DNG selected" width="32%">
</p>

*Preferences: general behaviour, and output format (TIFF here, or DNG for the raw scan), file
naming, folder, colour space and embedded profile and metadata.*

## Features

- **Scanning:** preview, per-frame scan areas, Scan All with manual-advance prompts, Scan Raw
  Only, multi-sample and multi-exposure, infrared capture, cancel at any time. The app reads
  what the scanner can do instead of assuming a model (`data/devices.toml` adds what SANE
  cannot report).
- **Scanner buttons** — Open **Preferences → Buttons** to test and configure single and
  double presses without moving the scanner. QuickScan scans with the roll settings or
  previews on a double press. IntelliScan scans a colour negative with IR when available
  or a black and white negative without IR on a double press. Each gesture can use its own
  capture profile. A final scan completes the active preview or adds a new frame to the
  roll. Keep the main window active and advance a manual holder yourself. Supported
  inputs include SANE's `scan` and `intelliscan` sensors and the original OpticFilm
  8200i (USB `07b3:130d`, revision 6.05) on a direct Linux USB connection.
- **Rolls and frames:** settings for the whole roll with per-frame overrides, frame detection,
  resizable crop rectangles, rotate/flip, fine straighten, keep/reject, per-frame undo.
- **Negative conversion:** density-space inversion with film base, dye crosstalk and colour
  cast correction, roll analysis, and a film profile library with a profile builder.
- **Tone and colour:** levels, curves, pipettes, colour wheel, selective colour, IT8
  calibration (through ArgyllCMS), colour-to-grey.
- **Cleaning and detail:** infrared dust removal, software dust removal, brush masks, unsharp
  mask, noise reduction, local contrast, a 1:1 loupe.
- **Output:** TIFF, JPEG, PNG, DNG, HDR RAW and HDRi RAW; ICC profiles; XMP/IPTC metadata and
  an EXIF capture date; naming templates; an export queue.
- **Immich** supports sending a copy to a library or album with optional metadata, including a separate location override for each batch.
- **Google Photos:** optional upload of each exported picture, into an album per roll (see below).

Help pages are in `help/` (open them with F1 in the app, or `yelp help/C`).

## Installing

The easiest way is the Flatpak, built automatically from the latest code on `main`.

```sh
# Once: add Flathub, where the GNOME runtime comes from
flatpak remote-add --if-not-exists --user flathub https://dl.flathub.org/repo/flathub.flatpakrepo

# Download and install the latest build
curl -LO https://github.com/borborborja/negative-vibes/releases/latest/download/negative-vibes.flatpak
flatpak install --user negative-vibes.flatpak

flatpak run io.github.cschalle.NegativeVibes
```

To update, download the bundle again and run the same `flatpak install` command. The Flatpak
is rebuilt whenever the program changes (not for edits to the documentation or screenshots), and
each build gets its own version and SHA256SUMS file. The newest bundles are on the
[latest release](https://github.com/borborborja/negative-vibes/releases/latest).
Builds from other branches and pull requests are available as workflow artifacts on the
[Actions](https://github.com/borborborja/negative-vibes/actions/workflows/flatpak.yml) page.

The release also has `negative-vibes-portal.flatpak`, which scans through the proposed
[scanner portal](https://github.com/cschalle/flatpak-scanner-portal) and is given no access to USB
devices. It only works on a system with that portal installed. It installs next to the other
one:

```sh
flatpak install --user negative-vibes-portal.flatpak
flatpak run io.github.cschalle.NegativeVibes.Devel//portal
```

## Building

Requirements:

- Rust 1.88 or newer (the code uses edition 2024 and let chains), and Meson 1.4 or newer;
- GTK 4.14 and libadwaita 1.4 or newer, with their development files;
- the SANE development files (`sane-backends-devel` on Fedora, `libsane-dev` on Debian and
  Ubuntu), because the app links libsane;
- the gettext tools (Meson's translation support needs them).

Optional at run time: Yelp for the help (F1) and ArgyllCMS for IT8 calibration (the Flatpak builds and bundles its own copy). There is no
Blueprint or lcms2 dependency, and no libclang: the libsane bindings are checked in.
`cargo test --workspace` needs only Rust, GTK, libadwaita and the SANE headers; Meson is for the
installed build.

```sh
meson setup _build
ninja -C _build
./run-devel.sh            # runs the development build from Cargo
cargo test --workspace    # headless tests for every crate
```

To build the Flatpak yourself:

```sh
flatpak-builder --user --install --force-clean build-flatpak build-aux/io.github.cschalle.NegativeVibes.json
```

`build-aux/` also has a development manifest (`*.Devel.json`); `build-aux/flathub/` has the one
for a Flathub release (see the notes there).

## Immich

Open **Preferences → Immich** and enter the server address including its reverse proxy prefix, if any. The optional trailing `/api` is accepted. Use HTTPS. Plain HTTP needs explicit consent for that server. Redirects are disabled. Log in with your Immich email and password, an API key, or a session token. A password is exchanged for a token and never saved. When requested, the system keyring stores the API key or session token for this server. Select **Saved sign-in** and press **Connect** to reuse it.

The client checks the server version and current user. Grant the key access to the current user, uploads and album listing. Creating, editing and adding to albums or updating asset details requires the matching permissions. See the [Immich API reference](https://api.immich.app/). You can create an album, choose a destination or edit an existing album name and description. The local export is always kept. Existing assets keep their metadata unless you opt in to updates. A retry in the same session reuses the received asset ID after an album or metadata failure.

Only a complete date is sent as a timeline date. A missing time is represented as local noon. Partial dates are carried in XMP and the description. An Immich server may use the scan date on its timeline. Location privacy covers structured fields. Check filenames, album titles and free text separately. See [data handling](docs/privacy.md).

## Google Photos

Exports can be sent to Google Photos as they are written (Export dialog, or the *Google Photos*
preset; sign in under Preferences). The app asks only for the add-only scope
(`photoslibrary.appendonly`), keeps the refresh token in the system keyring, and puts each roll in
an album it creates itself.

Sign-in needs a Google OAuth client of type *Desktop app* with the Photos Library API enabled.
Build with `NV_GOOGLE_CLIENT_ID` and `NV_GOOGLE_CLIENT_SECRET` set to bake yours in, or leave them
out and each user enters their own under Preferences > Google Photos. A client used by people other
than the Google Cloud project's test users has to pass Google's app verification first.

## Command line

`nv-cli` shares the scanning and processing code with the app: `scan`, `probe`, `render`,
`calibrate` and `profiles`. Run `cargo run -p nv-cli -- --help`.

## Calibrating the scanner (IT8)

A scanner profile makes the colours of slides true to your scanner. It needs ArgyllCMS
(`scanin` and `colprof`), a physical IT8.7/1 slide target, and the file of measured values for
that target's batch. This project does not ship measured values: they belong to the target's
maker, and each batch differs.

- **Where to get a target and its data.** The one tested here is a 35 mm Kodak Ektachrome IT8.7/1
  slide from [GWB Colour Card](https://gwbcolourcard.uk/). The batch code (for ours, `T100926`)
  is printed on the slide, small, and shows up in a scan; the data files for all batches are in
  the ZIP linked under "IT8 Reference Files" on [gwbcolourcard.uk/it8.html](https://gwbcolourcard.uk/it8.html).
  Its chart layout is the standard one, so Argyll's own `it8.cht` works. Other makers' targets
  (Wolf Faust, Kodak Q-60) come with their own data file and work the same way.
- **The batch matters.** The ZIP holds one file per batch of targets, and they differ: on our slide,
  a profile built from any other Ektachrome batch was 7 to 16 ΔE away from the right one's data
  (the right one scored 1.5). So use the code printed on the slide. It is small; it shows up in a
  scan.
- **In the app:** open **Calibrate with IT8 Target…** in the main menu. With the slide in the
  scanner press **Scan Now** (or choose an earlier scan). Choose the data: the maker's ZIP is
  picked up from your Downloads folder when it is there, and **Get Data…** opens the maker's page.
  Read the batch code in the picture of the scan, type it in (case and spaces do not matter),
  and press **Build Profile**. **Most Likely** fills the field in with the batch whose grey scale
  best matches the scan; it was right on our slide, by a small margin, so check it against the
  printed code. The profile is applied to the open frame.
- **From the command line:**
  `nv-cli calibrate --scan it8.pnm --reference it8_data.zip --batch T100926 --name it8-T100926`
  (or a single `.txt` for `--reference`), then
  `nv-cli render --image-type positive --scanner-profile it8-T100926 slide.pnm`. Without `--batch`,
  a ZIP uses the batch with the closest grey scale and says so.
- **What to expect.** On the GWB Ektachrome slide above, scanned at 1200 dpi on an OpticFilm
  8200i, the profile averages ΔE 1.5 (CIEDE2000; 2.8 as ArgyllCMS's `colprof` reports it, in
  CIE76) over the 288 patches, and the full pipeline lands within an average ΔE76 of 4.2 of the
  data, against 13 without the profile. Deep shadows are limited by the scanner, not by the
  profile (DESIGN.md §7.6 has the details).

## Layout

| Path | What |
|---|---|
| `src/` | The GTK application |
| `crates/nv-sane`, `nv-device`, `nv-acquire` | SANE binding, capabilities, acquisition |
| `crates/nv-process`, `nv-film`, `nv-export` | Pipeline, film profiles, output |
| `crates/nv-store`, `nv-calibrate`, `nv-cli` | Roll storage, IT8 calibration, CLI |
| `DESIGN.md` | How the application works: architecture, scanner layer, pipeline, testing, status |
| `docs/` | The original design history; the scanner portal proposal and prototype |

## Contributing a film profile or a scanner

Scanner quirks go in `data/devices.toml` (the header describes each field). Film profiles are
single JSON files; build one with *Create Film Profile…* from a scan of unexposed film base
and a grey step wedge exposed on the same stock, and send the file.

## Licence

GPL-3.0-or-later.

The Flatpak also contains [ArgyllCMS](https://www.argyllcms.com/) 3.5.0 (`scanin` and `colprof`,
AGPL-3.0, with its licence text in `/app/share/licenses/argyllcms`), built from the maker's
source. The application runs them as separate programs and does not link them. Its source is
the ZIP named in `build-aux/modules/argyllcms.json`.
