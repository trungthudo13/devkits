# DevKits

An offline desktop toolbox for developers, built with **Rust and egui/eframe**. DevKits runs on Windows, Linux and macOS with a native OpenGL UI, a shared light/dark theme, and no Electron or WebView.

## Tools

| Tool | Features |
| --- | --- |
| JSON Editor | Format, minify, validate, syntax highlighting, folding, escape/unescape |
| XML Editor | Format, minify, validate well-formedness, syntax highlighting |
| SQL Editor | Format, minify, syntax checking, keyword capitalization, alias alignment |
| Regex Editor | Live matching, capture groups, substitution and extraction |
| Text Diff | Edit both sides with live Myers diff and character highlights |
| Env Diff | Compare two `.env` / properties files, select source values, edit and copy the reconciled env |
| Cryptographic | MD5, SHA-256, SHA-512, Argon2id hash/verify; AES-256-GCM, RSA-OAEP-SHA256 age and SOPS + age encrypt/decrypt |
| Base64 | UTF-8 encode/decode, standard/URL-safe alphabets, random `ENCRYPTION_KEY_BASE64` generation |
| Keygen | RSA 2048/3072/4096-bit PEM keypairs, age X25519 identities/recipients, AES-256 Base64 keys |
| Random Password | Generate 1–1,000 passwords with configurable character groups |
| QR Generator | Preview QR codes and export PNG files |
| PDF Extraction | Review/rename embedded images, suggest/crop page regions, extract text, optional offline OCR |

Editors support UTF-8 files, clipboard operations, sample data, line numbers and indentation guides. `Ctrl+Enter` / `Cmd+Enter` formats the current JSON/XML/SQL document. Right-click an editor for its file and validation actions. JSON Format also repairs single-quoted strings and unquoted identifier-like keys/values (for example, `{halo:as,b:1}` becomes valid JSON). Numbers, booleans, null, duplicate keys and existing JSON escapes are preserved. Missing values, broken structure and ambiguous unquoted text such as `hello world` still report an error and leave the editor unchanged. Validate and Compress require strict JSON.

JSON Editor checks `{}`, `()`, `""` and `[]` pairs as you edit using a stack (iterative Depth-First Search). It reports missing or mismatched delimiters with line and column positions, ignoring brackets inside double-quoted strings and handling escaped quotes. “Delimiters balanced” describes pairing only; **Validate JSON** still checks full JSON syntax, which does not allow parentheses outside strings.

Open **Text Diff** and enter or load the compared/new text in **Compare — Left** and the original in **Original — Right**. Both panes stay editable, including while a comparison is running. Diff updates automatically 500 ms after the last edit to either side; **Compare** runs it immediately. Each side has Open, Paste and Copy; copying retains the exact source. Green `+` lines were added on the left, red `−` lines were removed from the original on the right, and stronger highlights identify changed characters within a line. Gaps align matching lines without adding characters to either source. Vertical scrolling is shared and horizontal scrolling is independent. **Example** loads a sample and **Clear** resets both sides.

Text Diff uses linear-space Myers with an explicit stack to align lines, then compares Unicode characters within changed line pairs. Inserting a line does not mark all following lines as changed. Case, spaces, tabs, blank lines and Unicode are significant. LF and CRLF are treated as equivalent without modifying source text; lone CR characters remain significant and the pane displays a `Contains \r` notice. A changed final newline is marked with `No newline at end of file`. Comparisons run in the background; new edits cancel obsolete work, and results from an older revision are discarded. Comparisons support up to 2 MiB per side and a shared budget of 50 million line/character comparison steps; errors keep both source texts editable.

The OS manages the title bar, window buttons, dragging, resizing, borders, corners and shadows. On macOS this restores the standard system window controls. Sidebar visibility, Always on top and Light/Dark/System theme choices are available in the application toolbar.

The icon at the far right of that toolbar opens **Settings**. The Settings sidebar lists **Keyboard Shortcuts**, where editor bindings can be changed or restored to defaults. In Settings, the toolbar icon changes to **Home**; it returns to the previously selected tool with its inputs, search and sidebar state preserved.

The UI follows the system light/dark preference and uses egui's default widget colors. Content widgets are rendered by egui, not native AppKit/Win32 controls. UI and editor fonts are loaded from the OS: SF/SF Mono on macOS (Helvetica/Menlo fallback), Segoe UI/Consolas on Windows, and Fontconfig sans-serif/monospace on Linux. Body text, buttons and monospace fields use 14 pt; headings remain 18 pt. Code rows and navigation text use a 21 pt line height. Navigation items are left-aligned with 1 pt top/bottom margins, 4 pt top/bottom padding, square corners and 1 pt hover/selection borders. Bundled fonts, including Noto Sans Mono, remain as fallbacks for missing fonts or glyphs; Phosphor icons are preserved. Font changes take effect after restarting the app.

## Env Diff

Open **Env Diff** and drop files onto the window, or click **Browse file 1**, then **Browse file 2**. Dropping one file fills File 1, and the next fills File 2. Dropping two files together loads them as File 1 and File 2 in the order supplied by the operating system. Once both files are loaded, another drop starts a new comparison from File 1. A two-file drop always starts a new pair; drops containing more than two files are rejected. The four columns are **Key**, **File 1**, **File 2**, and the editable **Result**. All keys from either file are included, keeping File 1's order and appending keys found only in File 2. Missing values appear blank. Every row defaults to File 1, including an empty Result for keys absent from File 1. Click a source value's radio button to use it, or type a custom value in Result. **Copy env** copies `key=value` lines using only the Result column, omitting results that are empty, contain only whitespace, or equal unquoted `null` (case-insensitive). Values such as `"null"`, `0`, `false` and other non-null strings are preserved exactly. Values in File 1, File 2 and Result wrap to fit their columns, and row heights grow to show the complete text. Wrapping does not add line breaks to the copied env.

Imports accept UTF-8 text up to 2 MiB per file, including a BOM and CRLF. Blank lines and full-line `#` / `!` comments are ignored. Keys are trimmed; values after the first `=` are preserved literally, including spaces, quotes, `#`, additional `=`, and escape sequences. Variables are not expanded. Duplicate keys use their last value and keep their first position. Invalid lines report their line number and leave the current comparison intact. Selecting a new File 1 starts a new comparison and requires selecting File 2 again. **Clear** resets both files. Hidden `.env` files can be shown through the native file picker's hidden-files option; **All files** also allows names such as `.env.production`.

Browse opens the native picker, reads the selected file and prepares the comparison in a background worker. The app remains responsive while waiting, with a loading indicator and one picker at a time. Canceling the picker keeps the current comparison. Clear or a successful file drop invalidates any pending picker result so it cannot restore stale data.

When both selected files share a name, their labels include the shortest parent-directory suffix that distinguishes them, for example `ABC/.env` and `XYZ/.env`, or `ABC/local/.env` and `XYZ/local/.env`. Hovering a label still shows its full path.

## Color system

`src/ui/design.rs` derives shared colors from egui's default visuals, including selection, warning and error colors. No Bootstrap theme overrides are applied. QR image pixels retain their original black/white values.

## PDF workflow

Import a PDF, then choose a workspace:

### Images & filenames

1. Click **Find embedded images** to extract original raster images into temporary storage.
2. Select an entry to preview it. Edit its suggested filename and uncheck images you do not need.
3. Click **Export selected** and choose a destination folder.

Suggested names come from nearby captions when a unique match is available. Vietnamese accents are removed, words are joined with underscores, and duplicate filenames get numeric suffixes. For example, `Súp bí đỏ` becomes `sup_bi_do.png`.

Caption matching is a geometric heuristic, not image recognition. It can be wrong on unfamiliar layouts: review the preview and names before exporting. Missing or ambiguous captions use numbered names. Image masks may be separate entries. An embedded collage remains one image; use **Page regions** to split it manually. `manifest.json` records the exported names, source pages and crop coordinates where applicable.

### Page regions

1. Choose a page and rendering size, then click **Load page**.
2. Click **Suggest image regions** to find separate foreground areas. Click a numbered box to select it, or draw a rectangle manually.
3. Enter its filename and click **Add region**. Alternatively, **Add all suggestions** queues the proposed regions with numbered names, skipping identical crops already queued at the same rendering size.
4. Open **Images & filenames** to preview crops, edit names, uncheck unwanted images or **Remove selected entry**, then export.
5. Repeat for other pages as needed.

This works with scanned pages, collages and vector graphics. Regions are rasterized at the selected page resolution; the rectangle shown in the preview is mapped to the full-resolution page. Region suggestions use background contrast and connected areas, not object recognition. They work best with separated photos on plain backgrounds, including lightly tinted scans. Touching photos, text blocks, full-bleed pages and complex backgrounds can produce missing or incorrect suggestions; inspect each crop and redraw it if needed. Detection proposes at most 64 regions per page and does not infer dish names or automatically split touching objects. **Export all pages** remains available when complete page PNGs are wanted.

### Text & OCR

- **Read text layer** extracts existing PDF text.
- **Check OCR languages** lists installed Tesseract language packs.
- **Run OCR** recognizes a selected page range. Enter `eng`, `vie`, or `vie+eng` as appropriate for installed packs.
- Review and edit the result, then **Copy** or **Save TXT** as UTF-8.

OCR runs locally and requires Tesseract. Accuracy and reading order depend on scan quality and layout. Text recognition does not automatically label image regions.

PDF work runs in a background thread with progress and cancellation. Import supports files up to 100 MiB and 2,000 pages. Text output is limited to 16 MiB. Page rendering supports up to 4,000 pixels on the longest edge. Oversized images can exceed the bounded preview decoder; page rendering is an alternative. A failed first image preview no longer discards the extracted image list; other entries remain available for review/export. Password-protected PDFs must be unlocked before import.

### PDF/OCR dependencies

PDF operations use Poppler's `pdfinfo`, `pdftoppm`, `pdfimages`, `pdftotext`, and `pdftohtml`. OCR additionally uses Tesseract and language data.

Ubuntu/Debian:

```sh
sudo apt install poppler-utils tesseract-ocr tesseract-ocr-eng tesseract-ocr-vie
```

macOS with Homebrew:

```sh
brew install poppler tesseract tesseract-lang
```

On Windows, install Poppler and optionally Tesseract, and add their executable directories to `PATH`. Install the required OCR language packs as well. Restart DevKits after installing these dependencies. The Windows and macOS installers do not bundle Poppler or Tesseract. The Debian package depends on Poppler and recommends OCR packages.

A batch extraction example is also available (uses automatic caption suggestions without interactive review):

```sh
cargo run --locked --example extract_pdf_images -- "menu.pdf" "output-folder"
```

## Data handling and limits

- No document contents are uploaded. Editor sessions are not automatically saved.
- PDF imports and previews use private temporary folders. They are deleted on normal cleanup; a crash or forced shutdown can leave temporary files behind.
- Export creates a new destination subfolder instead of overwriting existing images. Cancellation or failure removes that operation's partial folder.
- Clipboard actions use the operating system clipboard.
- JSON/XML/SQL processing accepts up to 2 MiB of input. “Compress” means text minification, not ZIP/gzip.
- JSON formatting preserves duplicate keys, exact number text and string escapes.
- XML mixed content and `xml:space="preserve"` documents are returned unchanged during formatting/minification. XML validation does not validate schemas or load external entities.
- SQL supports Generic, MySQL, PostgreSQL and SQLite syntax. Rewrites are checked against the parsed syntax tree. No queries are executed and database schemas are not checked.
- Regex uses Rust `regex`, not PCRE2; pattern look-around and backreferences are unsupported. Replacement capture references are supported. Limits: 128 KiB input, 4 KiB pattern, 1,000 matches, 64 capture groups, 2 MiB output.
- Passwords use the operating system random source, support lengths of 8–128 characters and include at least one character from every selected group.

## Base64 and encryption keys

Open **Base64 → Generate key** to create `ENCRYPTION_KEY_BASE64`. The default generates **32 random bytes (256 bits)** from the OS random source, then encodes them as standard padded Base64 (44 characters). Other sizes: 16, 24 and 64 bytes. Match the byte length to your application's cipher. Copy either the raw value or the complete `ENCRYPTION_KEY_BASE64=…` assignment. Keys are hidden by default and are not automatically saved.

The **Encode** and **Decode** header tabs convert UTF-8 text using standard or URL-safe Base64. Decoding accepts ASCII whitespace and unpadded input; invalid encodings are rejected. Binary output is shown as hex with its decoded byte count. Base64 is an encoding, not encryption. Text/decoded data is limited to 2 MiB and encoded input to 4 MiB.

## Cryptographic and Keygen

Open **Keygen** to generate RSA, age or AES keys. Public and private outputs have separate copy actions; private keys are hidden until revealed. Nothing is automatically saved. Use those keys in **Cryptographic → Symmetric / Asymmetric**, select Encrypt or Decrypt, paste UTF-8 text or ciphertext, and run. “Use result as input” switches direction; for asymmetric encryption, supply the corresponding public/private key. Expensive operations run in a background thread.

- **Hashing:** MD5, SHA-256 and SHA-512 produce lowercase hex digests of the exact UTF-8 input. MD5 is for legacy checksums, not password storage or security.
- **Argon2id:** generates a random 16-byte salt and a 32-byte hash, encoded as a `$argon2id$v=19$…` PHC string. Defaults: 19456 KiB memory, 2 iterations, parallelism 1. Parameters are editable; verification reads them from the PHC string. Limits: 262144 KiB, 10 iterations, parallelism 8, with at least 8 × parallelism KiB of memory.
- **AES-256-GCM:** accepts a Base64-encoded 32-byte key. Encryption generates a fresh 12-byte nonce and outputs `devkits:aes256gcm:v1:` followed by Base64 of `nonce || ciphertext || 16-byte tag`. Decryption rejects changed ciphertext or an incorrect key. This is a DevKits text envelope, not an OpenSSL file format.
- **RSA-OAEP:** SHA-256 for OAEP and MGF1, empty label. Public keys are SPKI PEM (`BEGIN PUBLIC KEY`); private keys are unencrypted PKCS#8 PEM (`BEGIN PRIVATE KEY`). Ciphertext is standard Base64. Maximum plaintext: 190/318/446 bytes for 2048/3072/4096-bit keys; use AES or age for larger text. Encrypted PEM and SSH key formats are not supported.
- **SOPS + age:** select YAML, JSON, `.env` or INI and paste the complete document, including its `sops` metadata. Decryption accepts one or more native age identities, one per line; comments from `age-keygen` files are accepted. Encryption accepts native age recipients, one per line. Requires the `sops` CLI (3.13+, available on PATH; macOS: `brew install sops`). The official CLI verifies the document MAC; plaintext and documents use stdin/stdout pipes, not temporary data files. SOPS input/output is limited to 8 MiB, with a 30-second timeout. Temporary folders contain only an empty configuration and empty key-source file. Missing SOPS, incorrect keys, wrong formats and damaged documents produce errors. Raw age mode detects SOPS ciphertext and directs you to this mode. See [SOPS stdin/stdout integration](https://getsops.io/docs/usage/advanced/).
- **age:** native X25519 `age1…` recipients and `AGE-SECRET-KEY-1…` identities, with standard ASCII-armored messages. This tool accepts one recipient/identity at a time; passphrase, SSH and post-quantum identities are not supported.
- Plaintext/hashing input is limited to 2 MiB, encoded AES/age input to 4 MiB, and key input to 16 KiB. Decrypted results must be UTF-8. Files and binary input are not supported in these tools.

Implementation references: [RustCrypto Argon2](https://docs.rs/argon2/0.5.3/argon2/), [AES-GCM](https://docs.rs/aes-gcm/0.10.3/aes_gcm/), [RSA](https://docs.rs/rsa/0.9.10/rsa/), and [age](https://docs.rs/age/0.11.5/age/).

## Run from source

Install a stable Rust toolchain. Windows builds use MSVC and Visual Studio C++ Build Tools. macOS builds require Xcode Command Line Tools.

Ubuntu build dependencies:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev libgl1-mesa-dev
```

Linux file dialogs use XDG Desktop Portal; install a backend appropriate for your desktop, such as `xdg-desktop-portal-gtk`.

```sh
cargo run --locked
```

The Cargo package and source binary retain the internal name `self-devkits` for compatibility. The application and installers are branded **DevKits**; the Debian launcher is `devkits`.

Linux includes an egui 0.31 IME compatibility fix for commit-only input from Fcitx5/Unikey. For X11, use a UTF-8 locale and `XMODIFIERS=@im=fcitx` in the application session.

On Linux, DevKits uses X11/XWayland when `DISPLAY` is available to support file drag and drop. With no X11 display it retains native Wayland, where the current window backend does not provide file-drop events; use Browse there.

## Validate and build

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python3 -m unittest discover -s tests -p 'test_*.py'
cargo build --release --locked --bin self-devkits
```

PDF integration tests run when Poppler is installed. OCR integration tests require Tesseract with English language data. Tests that need unavailable external tools report a skip message. CI installs these dependencies on Linux; core tests run on every platform.

## Installers

After building the release binary, use Python 3.11 or newer:

```sh
python3 scripts/package.py
```

The script uses the version from `Cargo.toml` and produces an installer plus a SHA-256 checksum in `dist/`:

| Platform | Output | Packaging requirement |
| --- | --- | --- |
| Ubuntu/Debian | `DevKits-<version>-linux-amd64.deb` | `dpkg-deb`, `objdump` (binutils) |
| Windows x64 | `DevKits-<version>-windows-x64-setup.exe` | NSIS (`choco install nsis -y`) |
| macOS Intel | `DevKits-<version>-macos-x64.dmg` | Xcode tools, `codesign`, `hdiutil` |
| macOS Apple Silicon | `DevKits-<version>-macos-arm64.dmg` | Xcode tools, `codesign`, `hdiutil` |

The `.deb` installs an application launcher, icon, binary and licenses. Install it with `sudo apt install ./DevKits-<version>-linux-amd64.deb` so dependencies are resolved. Windows installs per user, adds Start Menu shortcuts and includes an uninstaller. On macOS, drag `DevKits.app` to Applications.

Windows installers are not Authenticode-signed. macOS bundles receive an ad-hoc signature but are not Developer ID-signed or notarized; operating-system trust prompts may appear. No signing credentials are required by the build workflow.

## GitHub Actions CI/CD

`.github/workflows/ci.yml` uses standard public **GitHub-hosted runners**, not self-hosted runners:

- `ubuntu-22.04`: Linux amd64 `.deb`.
- `windows-2022`: Windows x64 installer `.exe`.
- `macos-15`: Apple Silicon `.dmg`.
- `macos-15-intel`: Intel `.dmg`.

Pushes, pull requests and manual dispatches run formatting, Clippy, tests, release builds and installer packaging. Each job uploads its installer and checksum as a downloadable Actions artifact, retained for 30 days.

For a release:

1. Update `Cargo.toml` and `Cargo.lock` to the desired version.
2. Commit the changes and push a matching tag, such as `v0.1.0`.
3. After all platform builds succeed, the release job publishes the installers and checksums to GitHub Releases.

The tag must match the Cargo version. Build jobs have read-only repository permissions; only the tagged release job has `contents: write`. Windows release binaries use a statically linked C runtime. Linux CI builds on Ubuntu 22.04; package metadata also checks the actual binary's minimum glibc symbol version.

Runner labels and availability are documented in [GitHub's hosted runner reference](https://docs.github.com/en/actions/reference/runners/github-hosted-runners).

## Architecture

The source is organized into three layers:

```text
src/
  main.rs                  # Entry point: ui::run()
  lib.rs                   # Public API and compatibility exports
  ui/
    app.rs                 # eframe lifecycle
    bootstrap.rs           # Fonts, native window and icon setup
    navigation.rs          # Shared tool metadata
    design.rs              # Semantic light/dark color tokens
    shell/
      window_chrome.rs     # Native window controls, rounded frame, resize
      navbar.rs            # Brand, search and tool navigation
      header.rs            # Consistent main-body title and description
      footer.rs            # Local-processing status, shortcuts and version
    components/            # Shared code editor and embedded brand assets
    tools/                 # Individual tool screens and presentation state
  business/
    documents.rs           # JSON/XML/SQL processing and source-file use cases
    password.rs            # Password constraints and generation
    qr.rs                  # QR generation
    regex.rs               # Regex matching, substitution and extraction
    pdf/                   # Extraction/OCR workflows, captions and crop proposals
  adapter/
    desktop.rs             # Native file pickers and clipboard access
    files.rs               # Bounded reads, snapshots and filesystem boundary
    images.rs              # Image decoding and PNG persistence
    pdf.rs                 # Typed Poppler/Tesseract operations
    process.rs             # Subprocess timeout, cancellation and platform paths
    workspace.rs           # Private temporary folders and cleanup
    random.rs              # Operating-system entropy
    ime.rs                 # Linux input-method compatibility
```

UI calls business services for application behavior. Business calls adapters for file/image I/O and external tools; adapters never import business or UI modules. UI also uses the desktop adapter for presentation-specific native dialogs and clipboard reads. Egui window commands and rendering remain in UI. Add future empty architectural folders with `.gitkeep`; all three layers currently contain working code, so none needs a placeholder.

`src/lib.rs` preserves the existing top-level functions and `pdf_tools`/`regex_tools` aliases for CLI consumers. New code should use the explicit `business` and `adapter` modules. Integration tests cover behavior across the refactor; architecture checks guard dependency boundaries.

Every tool uses the same navbar, body header, padded content area and footer. The JSON, SQL and Regex editors use 14px actions in borderless body headers with matching padding (JSON/SQL align right; Regex aligns left); other tools keep their controls inside the content area. The footer remains visible independently of long editor content.

## Application icon

`assets/devkits.svg` is the canonical logo. Generated `assets/icons/devkits.png`, `.ico`, and `.icns` are checked in, with a SHA-256 manifest to detect stale assets. The PNG is embedded as the native window icon; Linux installs the SVG desktop icon, Windows embeds the ICO into the executable and installer, and macOS declares the ICNS in the application bundle.

After changing the SVG, regenerate icons on Ubuntu:

```sh
sudo apt install python3-gi gir1.2-rsvg-2.0 python3-pil
python3 scripts/generate_icons.py
```

Ordinary builds do not need the icon-generation dependencies. Windows builds use `winresource` and the Windows SDK resource compiler (available with the documented Visual Studio build tools). CI packages the same icon assets on all platforms.

## License

DevKits is MIT-licensed. Noto Sans Mono is distributed under the SIL Open Font License; its license and attribution are included in `assets/fonts/noto-sans-mono/` and the installers. Third-party dependencies retain their respective licenses.
