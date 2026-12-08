# Lyrics

[Back to the README](../../README.md)

Tessel shows synced lyrics for whatever is playing on the PC. The drawing is done by
**[Bountiful Lyrics](https://github.com/Arpit-oo/bountiful-lyrics)**, Arpit's lyrics visualiser.
Tessel uses its core package unchanged, as a git submodule in `vendor/bountiful-lyrics`.

![Fisheye style with invented demo lines](../media/lyrics-demo-fisheye.png)

## Where lyrics show

- The **Lyrics screen**: full screen over the album art. Open it from a Lyrics card or the
  Media page. Tap to show the controls; they hide again after a few seconds.
- A **lyrics card** of any size on any page, in the same look.

## The look

Tap **Look** on the Lyrics screen. The look is saved per device.

- **Style:** Fisheye and Texting are featured at the top. Then Constellation, Garden, Codestyle,
  Brat, Zine, Riso, Riot, Typewriter and Karaoke (11 in all).
- **Backdrop:** Best for style, frosted art, film grain, cinematic, ambient, gradient, cover,
  night sky or black.
- **Font:** 16 lyric fonts from Bountiful Lyrics.
- **Edge glow** in the album's colours: Music, Orbit, Breathing, Still or Off.

![The Look panel](../media/lyrics-picker.png)

## Where the lyrics come from

The PC host looks the track up on [LRCLIB](https://lrclib.net) when the song changes, sending its
artist, title, album and length. It only asks while a deck is showing lyrics, and keeps the last
50 tracks in memory. Songs without synced lyrics show plain text, or "No lyrics for this song".

To turn lookups off completely, add this to `tessel.toml`:

```toml
[lyrics]
enabled = false
```
