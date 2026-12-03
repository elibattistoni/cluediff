# Bundled fonts

Geist and Geist Mono, used by the whole UI (see `docs/design.md`, "Type").

| File | Taken from | SHA-256 |
|---|---|---|
| `Geist-Variable.woff2` | `geist-font/Geist/webfonts/Geist[wght].woff2` | `3626eba547294501c8a4d662c7d9ea3b49734409a4c5a1ccf12fa86429b1687e` |
| `GeistMono-Variable.woff2` | `geist-font/GeistMono/webfonts/GeistMono[wght].woff2` | `5d93ee62680bbec1abc5405c2658311f9396f6f9a821ef8551ec463887e600d4` |
| `OFL.txt` | `geist-font/OFL.txt` | |

Source: the official release [vercel/geist-font v1.9.2](https://github.com/vercel/geist-font/releases/tag/v1.9.2),
asset `geist-font-v1.9.2.zip` (SHA-256
`15f066d58dcb99fb10014a49913009fdaf41e464cfb8851a44b44e593c95d3d8`, matching the digest
GitHub shows for the asset). Renamed only, not modified.

Licence: SIL Open Font License 1.1 (`OFL.txt`), which must ship with the fonts.

Not the `geist` npm package: it requires Next.js as a peer dependency, which npm would
install with it.

To update: download the new release zip, check its digest with
`gh release view <tag> -R vercel/geist-font --json assets`, copy the same three files, and
update this table.
