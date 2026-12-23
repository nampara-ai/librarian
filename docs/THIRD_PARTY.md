# Native engine and model notices

The library engine and the `gui` browser host are part of the Rust executable. The Mac window uses Swift and the AppKit and WebKit frameworks provided by macOS. The browser and Portal use their own web engines. Librarian supplies its HTML, CSS and JavaScript locally. Running these interfaces requires neither Python nor Node. The packaging scripts use Python.

Engine archives and OCR weights are pinned by URL and SHA-256 in `crates/librarian-native/src/engine-assets.json`. The native packager includes the selected engine files, upstream notices and digest manifests. `RUST-LICENSES.txt` contains dependency license declarations and available license and notice texts from the Cargo package sources.

The local Mac packager copies the engine directories supplied with `--engines`. Use a matching, trusted native distribution and preserve the notices with those components. A development app may omit Office or all bundled engines. Its `Contents/Resources/Runtime` directory contains the Rust notices, `LICENSE`, `licenses/`, `Cargo.lock`, this document and any supplied `engines/` directory. Ad hoc signing identifies a local build. It provides no vendor provenance or Apple notarization.

- PDFium: Chromium's PDF engine, distributed by [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries), Chromium build 8066. PDFium uses a BSD-style license and includes third-party notices; consult the bundled PDFium license files. Rust bindings are pinned to its compatible 7881 API surface.
- [ONNX Runtime](https://github.com/microsoft/onnxruntime), 1.22.0, MIT. This CPU runtime has binaries for all four supported native targets, including Intel macOS. Bindings use its compatible API 21 surface to retain explicit CPU execution; API 22 automatic-device selection in this runtime fails when no discoverable EP devices are registered. The runtime is taken from Microsoft's NuGet package `Microsoft.ML.OnnxRuntime` 1.22.0 (https://www.nuget.org/packages/Microsoft.ML.OnnxRuntime/1.22.0), which names source commit f217402897f40ebba457e2421bc0a4702771968e. The archives first pinned, on the GitHub releases page of microsoft/onnxruntime, answered HTTP 404 from November 2026. The Linux library in the NuGet package is byte-for-byte that of the original Linux archive. The package's LICENSE and ThirdPartyNotices.txt are installed in the engine directory.
- [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) PP-OCRv5 mobile detection and recognition models, official PaddleX ONNX exports, Apache-2.0. Model configuration and character dictionaries travel with the weights. The model family's automatic recognition supports English, Chinese, and Japanese; use configured Tesseract language data or a vision provider for other languages.
- [PaddleOCR.js](https://github.com/PaddlePaddle/PaddleOCR/tree/main/paddleocr-js), Apache-2.0, informed the preprocessing and CTC-decoding conventions. Librarian implements native preprocessing, region extraction, and decoding in Rust.
- Tesseract is an optional external program. It is not bundled. Its installation and language packs are selected by the user.
- Windows packages include the build environment's Visual Studio redistributable CRT DLLs beside the executable, with digests in `build.json`. These Microsoft components retain their original terms; see [Microsoft's redistribution documentation](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files) and [Visual Studio 2022 distributable-code list](https://learn.microsoft.com/en-us/visualstudio/releases/2022/redistribution). Packaging requires the Visual Studio redist directory rather than copying system DLLs.

Markdown diagrams use the common Mermaid flowchart syntax. The graphical reader displays diagram source. [Pele](https://pele.run/) is the preferred external renderer. Users can also open the source with other compatible renderers. Librarian supplies no Mermaid runtime. A syntactically valid diagram does not establish that a model has interpreted a figure correctly.

## PDF Studio

Librarian uses the public-domain American 2of12 and 6of12 spelling lists from Alan Beale's 12dicts 6.0.2. The spelling notice records the source, archive checksum and filtering rules. Both packages include `crates/librarian-core/data/README.md` unchanged as `licenses/12dicts-README.md`.

The macOS CLI and Desk include `librarian-vision`. The worker uses the Apple Vision framework supplied by macOS. Neither package redistributes the framework.

The optional local inference engine uses [llama.cpp](https://github.com/ggml-org/llama.cpp) under the MIT license. `tools/build_mac_inference.py` pins build b10470 at `34af94cd9ab277632e27caeec2d41de2fd091b31`. Stage the engine and its license separately for the Studio bundle. Neither the native CLI nor Desk includes it.

## Office renderer and print font

Full native distributions include LibreOffice 26.8.2 as a private headless office-layout engine. The [Document Foundation archive](https://downloadarchive.documentfoundation.org/libreoffice/old/26.8.2.2/) identifies this build as 26.8.2.2. Its platform archives and SHA-256 values are pinned in `tools/office_bundle.py`. Bundled licenses and notices travel with the engine. It runs with a separate profile and disabled document macros. [Command-line interface](https://help.libreoffice.org/latest/en-US/text/shared/guide/start_parameters.html).

The text print-layout renderer embeds Noto Sans Regular under the SIL Open Font License 1.1. The font and license are in `crates/librarian-native/resources/`; packages include the license. Source: [Noto fonts](https://github.com/notofonts/noto-fonts). Font rasterization uses fontdue. This basic print adapter does not implement complex-script shaping; native text is retained independently of the page image.
