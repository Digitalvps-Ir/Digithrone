# DigiThrone Relay

Relay is the DigiThrone desktop icon family. It uses a 24-unit grid, rounded
terminals and a rose detail that distinguishes related controls. Split uses a
branch, TUN uses a shield, Testing uses a gauge and Groups uses a stack.

The source is adapted from [DigitalVPS Motion Studio 3.1](https://github.com/Digitalvps-Ir/Digitalvps-Motion-Studio/tree/7eb4fcf5493cde7be994214d42e02acac1f5fbb1/labs/motion-studio-v3).
The 40 glyphs combine original desktop drawings with DV Precision and DV Duotone
role geometry. The user interface catalogue records the source revision. The
mark combines a white D and a rose T. Separate tray badges represent idle,
connecting, core, proxy and TUN. Windows executables and Setup use the same
ten-resolution ICO. Custom user overrides and third-party identities such as
WireGuard, service logos and running applications keep their own artwork.

## Editing the kit

- Edit the SVG bodies in `digithrone-ui-studio.json` and `digithrone-studio.json`.
- Use `currentColor` for foreground paths and `#fb496b` for secondary details.
- From the repository root, install `@resvg/resvg-js@2.6.2` in a temporary
  Node environment and expose its node_modules through NODE_PATH.
- Run `node script/icons/render.cjs <export-directory>` to regenerate the Qt
  resources and export both SVG and PNG families, tray vectors, mark and sheets.
  The export directory is optional. Commit regenerated application assets
  together with the edited sources.
- The Qt masks use white and red as channel data. ThemedIcon maps them to the
  current palette and caches by both colors, dimensions and scale. Explicit
  semantic tints, selected and disabled controls stay monochrome. Stylesheet
  URLs bypass the engine and use dedicated variants.
- Run DigiThroneControlsSmoke on Windows before publishing. It checks all
  40 glyphs at 100%, 150% and 200%, switches themes using cached icons,
  checks tray states at 16 px and renders LTR and RTL control strips.
