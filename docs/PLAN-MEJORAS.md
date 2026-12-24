# Qué podemos aprender de SilverFast y VueScan

La prioridad es poder digitalizar un carrete de 36 fotos en una sesión sin perder la selección, tener que repetir una captura o publicar una ubicación por accidente. Este análisis se basa en los manuales de los fabricantes. Las funciones dependen de la edición y del escáner. No se ha medido la calidad de imagen de los tres programas en el mismo aparato.

## Comparativa por tarea

| Tarea | SilverFast | VueScan | Negative Vibes 0.2.0 |
|---|---|---|---|
| Primer carrete | [WorkflowPilot](https://www.silverfast.com/silverfast9/) guía el proceso paso a paso. | [Input](https://www.hamrick.com/vuescan/html/vuesc29.htm) reúne el origen, el soporte y la captura. | «Nuevo carrete» pide un nombre y conserva el anterior. El asistente sigue disponible y el editor se puede usar directamente. |
| Secuencias | [JobManager](https://www.silverfast.com/about-silverfast-why-scanning-basics-of-scanning/why-silverfast/silverfast-feature-highlights/jobmanager-efficient-batch-processing-numerous-image-originals/) permite preparar trabajos con ajustes individuales. | La [lista de lotes](https://www.hamrick.com/vuescan/html/vuesc29.htm) permite indicar qué fotogramas procesar y preparar sus encuadres. | Ctrl y Mayús permiten elegir varios fotogramas. Se pueden girar, editar y exportar juntos mientras se escanea otro. El portanegativos manual se avanza a mano. |
| Color coherente | [NegaFix y la guía de SilverFast 9](https://www.silverfast.com/download/docu/silverfast9firststeps_en_2026-03-05.pdf) orientan la conversión según la emulsión. | VueScan explica cómo [fijar la exposición, la base y el color](https://www.hamrick.com/vuescan/html/vuesc16.htm) para una serie. | Perfiles de película, análisis del carrete, base común a partir de una referencia y copia de ajustes sin copiar las máscaras. La exposición del revelado se distingue de la que controla el escáner. |
| Sombras densas | [Multi-Exposure](https://www.silverfast.com/about-silverfast-why-scanning-basics-of-scanning/why-silverfast/silverfast-feature-highlights/multi-exposure-more-dynamic-range-for-scanning-more-details-less-noise/) combina capturas con exposiciones distintas. | El [manual de entrada](https://www.hamrick.com/vuescan/html/vuesc29.htm) describe controles de adquisición que dependen del hardware. | El muestreo múltiple promedia lecturas. Una exposición larga adicional exige que el controlador ofrezca ese control. |
| Polvo y rayas | [iSRD y SRDx](https://www.silverfast.com/download/docu/silverfast9firststeps_en_2026-03-05.pdf) cubren corrección infrarroja y por software. | [Filter](https://www.hamrick.com/vuescan/html/vuesc31.htm) incluye limpieza por infrarrojos, grano y nitidez. | Puede guardar el plano infrarrojo, marcar defectos, proteger detalles y reparar con pincel. Para blanco y negro de plata conviene la limpieza por software. |
| Archivo y reprocesado | [SilverFast HDR](https://www.silverfast.com/download/docu/silverfasthdr9firststeps_en_2026-03-05.pdf) permite separar captura y tratamiento posterior. | El [flujo RAW de VueScan](https://www.hamrick.com/vuescan/html/vuesc15.htm) permite volver a procesar un lote. | Cada carpeta `.nvroll` conserva los originales y sus ajustes. Se pueden importar archivos compatibles y volver a exportar en TIFF, JPEG, PNG o DNG. |
| Compartir | El [manual de SilverFast 9](https://www.silverfast.com/download/docu/silverfast9firststeps_en_2026-03-05.pdf) describe la selección del formato y del destino. | [Output](https://www.hamrick.com/vuescan/html/vuesc33.htm) permite configurar los archivos de salida. | La exportación local puede enviar una copia a Immich, con álbum y metadatos. Cada envío conserva su destino aunque cambies de carrete. |

## OpticFilm 8200i original

VueScan distingue el [8200i](https://www.hamrick.com/vuescan/plustek_opticfilm_8200i.html) de la [revisión posterior](https://www.hamrick.com/vuescan/plustek_opticfilm_8200i_new.html). La referencia para esta aplicación son los [dispositivos de SANE](https://www.sane-project.org/lists/sane-mfgs-cvs.html) y el [código del controlador incluido en el paquete](https://github.com/cschalle/OpticFilm8200i-sane/tree/f0f20a47812e6b22cb1c87425d3bd252381e7f28/backends/backend).

| Versión | Qué debe mostrar la aplicación | Comprobación pendiente con el equipo físico |
|---|---|---|
| `07b3:130d`, GL845 | `genesys`, avance manual, resolución según SANE. Si aparecen las dos fuentes de transparencias, permite una pasada de infrarrojos independiente. | Previsualizar a 900 ppp, encuadrar, escanear a 1800 y 3600 ppp, medir el desplazamiento del canal IR y comprobar que el segundo intento después de detener funciona. |
| `07b3:1825`, GL128 | Preferencia por `plustek8200i` cuando dos controladores apuntan al mismo dispositivo USB. Captura en varios planos si está disponible. | Comparar el encuadre y los canales con una referencia de la misma unidad. Probar los botones solo si se anuncian como sensores. |

En una unidad original, `nv-cli probe` con SANE 1.4.0 detectó 16 bits, 900, 1800, 3600 y 7200 ppp, una ventana de 36,33 × 25 mm y una fuente infrarroja independiente. La consulta de capacidades no requiere capturar una imagen.

La prueba automatizada con un dispositivo simulado comprueba el orden de selección de la fuente, el modo, la profundidad, la resolución y el área. Una pasada IR truncada debe dejar el color a salvo. La respuesta óptica de cada unidad y la alineación mecánica requieren película real.

## Quince mejoras propuestas para las siguientes versiones

Ordenadas por utilidad para un escáner de avance manual. Son propuestas para validar, aparte de los cambios incluidos en 0.2.0.

| Prioridad | Mejora | Cómo comprobar que aporta valor |
|---|---|---|
| 1 | Biblioteca de carretes recientes con miniatura y última edición | Reabrir un carrete por nombre sin buscar su carpeta. |
| 2 | Hoja de contactos con filtros de estado y puntuación | Encontrar en una cuadrícula las fotos pendientes de un carrete de 36. |
| 3 | Comparador antes y después, con zoom sincronizado | Desde 0.3.0 puedes revisar la limpieza con **Ctrl+B** y ver la máscara. Queda pendiente comparar la exposición. |
| 4 | Comprobación de enfoque y estabilidad del portanegativos | Comparar la nitidez de dos pasadas de una misma foto y localizar el borde peor enfocado. |
| 5 | Vista de registro RGB e infrarrojo | Superponer las dos capturas y ajustar la compensación por escáner. |
| 6 | Aviso de altas luces y sombras recortadas por canal | Poder detectar una captura saturada antes de mover el portanegativos. |
| 7 | Asistente de exposición de hardware a partir de una tira de prueba | Mantener una exposición física reproducible solo cuando el controlador permita leerla y fijarla. |
| 8 | Cola persistente de exportaciones y envíos | Recuperar los trabajos después de cerrar, validar la cuenta y reanudar sin duplicados. |
| 9 | Copia de seguridad verificable del carrete completo | Trasladar originales, perfiles y ajustes a otro ordenador y detectar archivos ausentes. |
| 10 | Versiones de revelado con nombre | Alternar entre dos interpretaciones de la misma foto sin perder los ajustes de ninguna. |
| 11 | Importación de metadatos CSV y XMP | Vincular el cuaderno de campo por número de fotograma y revisar los conflictos antes de aplicarlos. |
| 12 | Mapa de puntos del carrete | Elegir varias fotos en un mapa y poder desactivar la descarga de cartografía. |
| 13 | Secuencia de fechas por intervalos | Proponer un intervalo para un viaje y conservar la precisión original de cada fecha. |
| 14 | Exportación simultánea de máster y copia ligera | Conservar el TIFF de archivo y enviar solo el JPEG al álbum seleccionado. |
| 15 | Informe de diagnóstico compartible | Exportar capacidades SANE y tiempos de captura sin fotos, rutas personales, coordenadas ni credenciales. |
