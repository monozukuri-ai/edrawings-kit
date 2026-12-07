# Supported platforms, formats, and limitations

English | [日本語](ja/support.md)

## Runtime platforms

| Component | Target |
| --- | --- |
| Python | CPython 3.10–3.14, standard builds with the GIL |
| Linux wheel | x86_64, glibc 2.34 or later |
| Windows wheel | x86_64 |
| macOS wheel | arm64, macOS 11 or later |
| Source build | Rust 1.88 or later, maturin/PyO3 |

Wheels use the `cp310-abi3` tag. CI tests Python 3.10–3.14 on Linux and 3.10 and 3.14
on Windows and macOS. Python 3.11–3.13 on Windows/macOS, free-threaded Python, PyPy,
and other architectures are not qualified.
The parser does not require eDrawings or the HOOPS SDK at runtime.

## Files and data

| Area | Supported scope |
| --- | --- |
| Containers | Raw HSF, standard ZIP, and supported ZIP containers with a 92-byte prefix. A W3D stream, the 3D section of a DWF or DWFx package, is read as raw HSF once the caller has taken it out of the package |
| ZIP | Store/Deflate, entry listings, extraction with resource limits, CRC/SHA-256 |
| HSF | A limited set of 7.00 / 8.05 / 10.02 / 12.00 / 12.15 / 13.05 / 14.50 / 16.10 / 17.85 / 18.00 / 19.00 / 19.10 / 20.90 / 21.00 / 21.15 opcodes, internal zlib compression, source references, and unparsed ranges |
| Geometry | Stored values for supported Shell/Mesh, line, polyline, polygon, circle, arc, ellipse and elliptical arc records; quantized and connectivity-compressed Shells, quantized Meshes and quantized polyline batches are decoded to points and triangles |
| Text | Known encoding conventions, with raw bytes and source references retained |
| Attributes | Stored information for supported colors, visibility, matrices, line styles, fonts, glyphs, and rendering settings |
| Documents | Supported sheets/views, component trees and local transforms, multiple configurations, and limited drawing units |
| Product-specific User Data and images | Explicitly selected experimental profiles only |
| Display bundles | Estimated placements from the stored segment tree, matrices, includes and repeat instances; one saved configuration; colours from HSF, `materials.xml` or `defaultcolor` (for W3D streams and eDrawings streams before HSF 14.50, the HSF colours include the diffuse colour of Color records, their transmission as alpha, and colour locks); names from options, text and User Index Data; `model_units` when written; the active configuration and eDrawings' display-state visibility (hidden components left out unless requested); preview extraction |
| Writers | SOLIDWORKS eDrawings writers (HSF 19.10, 2014–2026; HSF 20.90, SOLIDWORKS 2024–2026, with internal revisions 49–51; HSF 17.85 and 18.00, SOLIDWORKS 2011 and 2012, revisions 43 and 44), eDrawings' DXF/DWG reader drawings (HSF 18.00 at revision 43, and 19.10), the Creo 11 eDrawings publisher (HSF 21.15, revision 51, including its connectivity-compressed Shells), the Creo 10 publisher (HSF 21.00, revision 50), the Pro/ENGINEER Wildfire 4 publisher (HSF 19.10, revision 48), the CATIA V5 publisher (HSF 19.00, revision 45), the Creo Elements/Direct publisher (HSF 19.10, revision 45) and eDrawings 2026 HOOPS Exchange imports (3DF 20.10 records behind a 19.10 header: priority, user index data, three-word rendering options, backquoted names); older 8.05 / 14.50 / 16.10 (revision 41) profiles, and the early SOLIDWORKS eDrawings writer's HSF 7.00 (revision 17: a header that ends with its revision string, uncompressed byte-format images, callback records); eDrawings writers between them at HSF 10.02 (revision 26) and 13.05 (revision 35), and the header of 12.00 (revision 33), whose Shell collections are not read; W3D streams at HSF 12.15 and 14.50 (the NUL-terminated version line, geometry attribute scopes, Shells whose points follow the connectivity stream uncompressed) |

ZIP64, split or encrypted ZIP archives, unknown compression methods, and HSF data
or writers outside the supported profiles are not supported. Semantic processing
also remains incomplete for mesh compression, LOD, images/textures, style
references, clipping, and other features. Use `edrawings_kit.build_info()` or
`edrawings-kit info` to inspect the available capabilities.

## Interpreting results

Reading geometry definitions does not necessarily establish world placement or
final appearance. Check `placement_status`, the document `assessment`, each
inventory and attribute status, and diagnostics. By default the parser does not
emit uncertain placements when unresolved information remains; `read_display()`
and `placement="scene_graph_v1"` return estimates that are labeled as such and
never claim the producer's arrangement.

The project does not provide support for all eDrawings files, rendering equivalent
to the official viewer, editable B-Rep or modeling history, recovery of original
CAD dimensions, tolerances, or origins, or export to CAD formats. It does not infer
unit or dimension semantics solely from a file extension or stored numeric text.

The API and JSON schema may change between 0.x releases. Record the version and backend identity
from `build_info()`, and check compatibility against your inputs and outputs when
upgrading.
