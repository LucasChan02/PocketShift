# Bundled interface assets

The interface uses the IBM Carbon Design System and IBM Plex Sans. PocketShift is an independent utility.

- [Carbon styles](https://www.npmjs.com/package/@carbon/styles) 1.122.0, [Carbon icons](https://www.npmjs.com/package/@carbon/icons) 11.94.0 and [Carbon pictograms](https://www.npmjs.com/package/@carbon/pictograms) 12.90.0 are copyright IBM Corp. and contributors. See [Apache License 2.0](Carbon-LICENSE.txt). The selected Sass modules are compiled with the Gray 100 theme. Selected SVG assets are embedded as symbols in `web/index.html`. The music and video pictograms are composed into a file illustration. Application layout and additional styling are in `web/style.css`.
- [IBM Plex Sans](https://www.ibm.com/plex/) by IBM Corp. is distributed under the [SIL Open Font License 1.1](IBM-Plex-LICENSE.txt). The Latin WOFF2 files for weights 300, 400 and 600 are from `@fontsource/ibm-plex-sans` 6.0.1, renamed for use in this app.
- FFmpeg and Python are separate runtime requirements. The software package does not redistribute their executables.

To regenerate the Carbon CSS, run the following commands from the PocketShift folder with Node.js installed. This is only necessary if you change the Sass imports or theme.

```sh
npm install --no-save --ignore-scripts @carbon/styles@1.122.0 sass@1.109.0
npx sass --quiet --no-source-map --style=compressed --load-path=node_modules design/carbon.scss web/carbon.css
```

