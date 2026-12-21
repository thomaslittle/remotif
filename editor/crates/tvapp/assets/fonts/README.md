# Designer font assets

New Designer fonts are sourced from the official [Google Fonts repository](https://github.com/google/fonts/tree/main/ofl), with each upstream `OFL.txt` copied beside its family in `brand/fonts/designs/`. Android's generated `assets/licenses/` includes those notices. The desktop and launcher use the same font binaries. Geist is reused from `editor/vendor/bezel-ui/assets/fonts/Geist.ttf` with its existing SIL Open Font License notice. Outfit remains shared from `launcher/app/src/main/res/font/outfit.ttf` with its notice in `launcher/FONT-LICENSE-OFL.txt`.

Official upstream source directories:

- Anton: https://github.com/google/fonts/tree/main/ofl/anton
- Archivo Black: https://github.com/google/fonts/tree/main/ofl/archivoblack
- Montserrat: https://github.com/google/fonts/tree/main/ofl/montserrat
- Oswald: https://github.com/google/fonts/tree/main/ofl/oswald
- League Spartan: https://github.com/google/fonts/tree/main/ofl/leaguespartan
- Lilita One: https://github.com/google/fonts/tree/main/ofl/lilitaone
- Jaro: https://github.com/google/fonts/tree/main/ofl/jaro
- Rethink Sans: https://github.com/google/fonts/tree/main/ofl/rethinksans
- Inter: https://github.com/google/fonts/tree/main/ofl/inter
- Poppins: https://github.com/google/fonts/tree/main/ofl/poppins
- Geist: https://github.com/vercel/geist-font/tree/main/fonts/Geist

Barlow Condensed, Bebas Neue and Instrument Serif were already bundled and are reused. Gotham is
proprietary; it is omitted pending an app-distribution license for desktop and Android embedding.
