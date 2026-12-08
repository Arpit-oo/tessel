# Shot list (Task 7)

The README and guide pages already point at these files. Capture them from the Galaxy Tab A8 on the
release APK, then save them here with exactly these names.

Rules for every shot:

- **No real song lyrics and no real song, artist or album names.** Before you capture any lyrics
  or now-playing shot, play a demo track with invented metadata ("Demo Artist", "Tile Song") and
  invented lyric lines. Bountiful Lyrics needs synced LRC text, so use a local test LRC.
- No personal data: no real device names, IPs, tokens, pair codes, process lists with private
  names, or wallpapers that are personal photos.
- PNG for stills (screencap, then crop off the Android status bar if it shows notifications).
  The GIF is under 8 MB, about 12 fps and 960 px wide.
- The four PNGs that are in this folder now (lyrics-fisheye, lyrics-texting, wallpaper-frosted,
  wallpaper-grain) show real lyrics or media titles. They are in `.gitignore`. Don't commit them or
  reuse their names.

| File | Screen | Orientation | What to show |
| --- | --- | --- | --- |
| `demo.gif` | Deck → edit → Customise → Lyrics | Landscape | 10–15 s: tap a media card, open edit mode and drag a card, switch preset Ember → Synth, open the Lyrics screen (Fisheye) |
| `deck-landscape.png` | Deck, Home page | Landscape | Ember preset, glass cards, dot-matrix clock, now playing (demo track), CPU/RAM/GPU gauges |
| `deck-portrait.png` | Deck, Home page | Portrait | Same page in its portrait layout |
| `approval.png` | Agents screen | Landscape | One waiting Claude Code request (a harmless `Bash` command like `npm test`) with Deny and hold-to-Allow |
| `approval-locked.png` | Android lock screen | Portrait | The Allow / Deny notification for a non-Bash tool (for example `Edit` on `README.md`) |
| `edit-mode.png` | Edit mode | Landscape | Corner handles, the edit bar with Undo, the page strip, a card mid-drag |
| `card-editor.png` | Card editor sheet | Landscape | A hotkey card open in the editor, with the hotkey builder showing `Ctrl+Shift+P` |
| `customise.png` | Customise sheet | Landscape | Preset row (Ember, Midnight, Synth, Paper, Moss, Mono) and the wallpaper picker |
| `presets.png` | Deck | Landscape | Collage of the same page in Ember, Synth, Paper and Mono (four captures, stitched 2×2) |
| `wallpaper-aurora.png` | Deck | Landscape | Aurora live wallpaper behind glass cards |
| `lyrics-demo-fisheye.png` | Lyrics screen | Landscape | Fisheye style, invented lines, frosted backdrop, edge glow |
| `lyrics-demo-texting.png` | Lyrics screen | Landscape | Texting style, invented lines, grain backdrop |
| `lyrics-picker.png` | Lyrics → Look panel | Landscape | Fisheye and Texting feature cards, the other styles, backdrops, fonts, glow |
| `processes.png` | Processes sheet | Landscape | Sorted by CPU, with the End task button (only generic processes visible) |
| `pc-settings.png` | PC browser, tray → Settings… | Desktop, 1600×1000 | The PC editor with *Editing for* and a device selected |
| `pair.png` | App connect screen | Portrait | "Connect to your PC" with Scan QR, address and USB |
| `pair-page.png` | PC pair page | Desktop | QR and 6-digit code (blur or regenerate the code; it expires anyway) |
