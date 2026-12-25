# The scalable fonts (256-APP-0324)

PT Serif in four looks and PT Mono, by ParaType: Latin, Cyrillic with the old letters and those of Russia's other languages, no Greek. `tests/opentype_host.rs` checks `mind::opentype`, `raster` and `shape` with them; the page view of `read` (266, stage 5) is to embed them. **The files are unchanged:** the names "PT Sans", "PT Serif", "PT Mono" and "ParaType" are reserved, so a changed font would need another name.

- **Source:** the npm packages `@expo-google-fonts/pt-serif` 0.4.1 (SHA-256 of `pt-serif-0.4.1.tgz`: `e389c34deddccd1db2ee8fb320bd301155a7820301240bf6e195e46b374a85f2`) and `@expo-google-fonts/pt-mono` 0.4.1 (`02d13ea2a2997d14bf91a5e17fa4664ff49025f996e6eacb6b3ca748698666b4`), fetched from `registry.npmjs.org` on 2026-12-25. They carry the files of Google Fonts.
- **Licence:** SIL Open Font License 1.1, Copyright (c) 2010, 2011, ParaType Ltd. ([text](../../LICENSES/OFL-1.1-pt-fonts.txt), as the package `pt-mono` has it). The fonts' own names say the same.

| File | In the package | Version | Bytes | SHA-256 |
|---|---|---|---|---|
| `PTSerif-Regular.ttf` | `400Regular/PTSerif_400Regular.ttf` | 1.000W | 215516 | `13d9f82f41fcd7d2813dc0a44a9639dec0c1e9a922ab96c7de8dec467c3dec55` |
| `PTSerif-Italic.ttf` | `400Regular_Italic/PTSerif_400Regular_Italic.ttf` | 1.000W | 232264 | `b75d426f372d18a53a4f7206b1cb90816432f699ba106ed8d1a79aef79622666` |
| `PTSerif-Bold.ttf` | `700Bold/PTSerif_700Bold.ttf` | 1.000W | 196092 | `e868267095de0f61d908dfc18de98c5fc7b9185c8505a814f0fbb8eac627ecc5` |
| `PTSerif-BoldItalic.ttf` | `700Bold_Italic/PTSerif_700Bold_Italic.ttf` | 1.000W | 193752 | `8c97cd67f86c470eec73f5795affc6303c0fadf682df48f0b0d837a3900cfbce` |
| `PTMono-Regular.ttf` | `400Regular/PTMono_400Regular.ttf` | 1.001W | 169480 | `51b98478119b183da968d15ed172f9d0ce491e1f89f0d62b1aa230bac35dcb46` |

`tests/data/fonts/reference.txt` holds what FreeType 2.13.2 draws of 14 of their letters and how HarfBuzz 8.3.0 sets seven lines; `scripts/font_reference.py` writes it from the two libraries of the machine.
