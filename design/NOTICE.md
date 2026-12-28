# Bundled interface assets

The desktop app recreates the IBM Carbon Design System's Gray 100 theme natively with the Iced toolkit and uses IBM Plex Sans. PocketShift is an independent utility.

- The colour tokens, spacing and component styles in `crates/pocketshift-gui/src/theme.rs` follow [Carbon](https://carbondesignsystem.com/) Gray 100. The SVG icons in `crates/pocketshift-gui/assets/icons/` and the music and video pictograms composed into `assets/files-art.svg` come from [Carbon icons](https://www.npmjs.com/package/@carbon/icons) 11.94.0 and [Carbon pictograms](https://www.npmjs.com/package/@carbon/pictograms) 12.90.0, copyright IBM Corp. and contributors, under the [Apache License 2.0](Carbon-LICENSE.txt).
- [IBM Plex Sans](https://www.ibm.com/plex/) by IBM Corp. is distributed under the [SIL Open Font License 1.1](IBM-Plex-LICENSE.txt). The Latin subsets for weights 300, 400 and 600 in `crates/pocketshift-gui/assets/fonts/` were converted to TrueType from `@fontsource/ibm-plex-sans` 6.0.1. Text in other scripts falls back to system fonts.
- Release packages include an FFmpeg build compiled with non-free components (including the Fraunhofer FDK AAC encoder). Its build configuration and licence text are shipped in the package's `LICENSES` folder. Such a build is not redistributable under the GPL; the project owner accepts this for their own packages.
