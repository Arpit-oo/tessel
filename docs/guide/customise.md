# Customise

[Back to the README](../../README.md)

Tap the **palette** on the deck to open Customise. The PC settings window has the same controls.

![Customise sheet](../media/customise.png)

## Look applies to

Choose **All devices** or **This device** first. A per-device look sits on top of the shared one.

## Presets

| Preset | Feel |
| --- | --- |
| Ember | Warm violet glow (the default) |
| Midnight | Cool blue-black |
| Synth | Neon magenta and cyan |
| Paper | Light, with ink accents |
| Moss | Deep forest green |
| Mono | Pure greys, outlines |
| Ink | Black ink on cream, sticker cards with a hard shadow |
| Candy | Coral, teal and sunflower blocks on pink |
| Arcade | Wine-dark, hot red glow |
| Blob | Cream sticker cards on navy under melting cream drips |

A preset sets accent, text colours, card style, radius, gap, font, opacity and blur in one go. You
can then change any of them.

## Omarchy themes

The **Omarchy** section has the 24 themes that ship with [Omarchy](https://omarchy.org): Tokyo
Night, Catppuccin, Catppuccin Latte, Ethereal, Everforest, Flexoki Light, Gruvbox, Hackerman, Jade
Horse, Kanagawa, Last Horizon, Lumon, Lupine, Matte Black, Miasma, Nord, Retro 82, Ristretto, Rosé
Pine, Solitude, Starship, Anduril Bluechip, Vantablack and White. Tap one like any preset (Undo
works the same way).

How a palette becomes a deck look:

- **Accent:** the theme's `accent` (else its blue).
- **Text:** the theme's foreground. If it isn't readable (at least 4.5:1) on the wallpaper and on
  the cards, Tessel moves it towards white (dark themes) or black (light themes) just far enough.
- **Muted text:** the theme's dim foreground, moved towards the text until it reads too.
- **Cards:** glass, radius 10, gap 10, JetBrains Mono (Omarchy's terminal look).
- **Wallpaper:** a gradient of the theme's own colours (darker background, background and an
  accent glow; light themes go from the background to a faint accent tint). Built-in themes have
  no pictures.

In `tessel.toml` the names are `omarchy-<name>`, for example `preset = "omarchy-tokyo-night"`.

### Import a community theme

Any Omarchy theme on GitHub or GitLab can be imported:

1. Open **Customise** and scroll to **Imported**.
2. Paste the theme's git URL, for example `https://github.com/Justikun/omarchy-osaka-jade-theme`.
   `owner/repo`, a `.git` ending and `git@github.com:owner/repo.git` work too.
3. Tap **Import Omarchy theme**. The PC (not the tablet) downloads it and shows each step.
4. Tap the new card to apply it. If the theme has several backgrounds, pick one under the cards,
   or **Palette** for the colour gradient instead.

What the import does:

- Reads `colors.toml`, or `alacritty.toml` for older themes (a `light.mode` file marks a light
  theme).
- Downloads up to four pictures from the theme's `backgrounds/` folder. Pictures over 15 MB, or
  that don't open as JPEG, PNG or WebP, are skipped.
- Only talks to github.com, api.github.com, raw.githubusercontent.com, codeload.github.com and
  gitlab.com, over HTTPS.
  Nothing from the theme runs: Tessel reads the colours and stores the pictures, that's all.
- Saves the theme as `%APPDATA%\Tessel\themes\<name>.toml` and its pictures in
  `%APPDATA%\Tessel\wallpapers\`. In `tessel.toml` it is `preset = "imported-<name>"`. The theme
  file holds the palette and the look made from it; you can edit it by hand.

Importing the same repository again updates it. **Delete** (tap twice) removes the theme file;
it is refused while a device uses the theme, so pick another look first. Its pictures stay in the
wallpapers folder.

GitHub allows 60 unauthenticated API requests an hour per address, and an import uses one (the
file list); the files then come from raw.githubusercontent.com. When the limit is used up, or
raw.githubusercontent.com is blocked on your network, Tessel downloads the theme's archive from
codeload.github.com instead (up to 100 MB) and takes the same files out of it.

The built-in Omarchy palettes come from [basecamp/omarchy](https://github.com/basecamp/omarchy)
(MIT licence, Copyright (c) 37signals, LLC).

## Cards

- **Style:** glass, solid, outline, minimal, ink (thick outline and hard shadow), candy (cards cycle
  through coral, teal, sunflower and cream) or glow (accent-tinted with a soft glow).
- **Sliders:** opacity, glass blur, corner radius, gap, icon size.
- **Font:** Plus Jakarta Sans, DM Sans, Space Grotesk, JetBrains Mono.
- **Accent:** pick any colour, or **From album art** to follow what's playing.

## Wallpapers

- None, a colour or a gradient.
- **Photo** (your own picture, from the Android photo picker), with blur and saturation.
- **Live:** Aurora, Orbs or Grain, or the still patterns Drip and Sparkle.
- **Album art:** drift, frosted, film grain, cinematic or ambient.


## Performance

**Auto** keeps full looks and steps down by itself when frames drop. **Best looks** always runs at
full quality. **Smooth** uses a lighter live wallpaper and blur. This is stored per tablet.

Hold **Peek** in Customise to see the deck behind the sheet.
