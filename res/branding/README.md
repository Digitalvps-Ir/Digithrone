# DigiThrone artwork

The compact menu and overflow assets follow the studio's 24-unit paths with
slightly wider strokes for small desktop controls. The light chevron and
overflow variants are dark ink for Qt stylesheet URLs, which bypass ThemedIcon.
Keep those variants when syncing the upstream masks.

The mark uses the charcoal and red palette of DigitalVPS and DigitalDNS.
The desktop action icons draw from the **DV Precision** collection in
[DigitalVPS Motion Studio](https://github.com/Digitalvps-Ir/Digitalvps-Motion-Studio).

`digithrone-ui-studio.json` records the source revision, SVG geometry, and
original additions for desktop actions missing from the collection. The masks
are synced from the studio's **DV Precision** roles (including its `more`,
`sun`, and `moon` glyphs for `menu-dots`, `sun`, and `moon`); the supplement
entries cover desktop actions the studio has no matching role for yet.
`control-check.png`, `control-minus.png`, and `control-dot.png` are the 16px
state glyphs drawn by themed checkboxes, indeterminate controls, and radio
buttons. `motion/` contains the raster masks used by Qt and the variants for the
Windows notification area. The renderer tints the masks to the active
palette. Operating system icons, website and country marks, and generated
QR codes retain their own identities.

Live motion follows the studio's Pulse/Reveal language with short, opacity-only
transitions: the header status dot animates a small connecting ring or running
halo (paused while the window is hidden or minimised), the header, connection
strip and footer cards reveal once on first show, tab changes fade briefly, and
theme switches use a short surface wash. Effects are removed as soon as each
transition ends so normal native painting stays fast.
