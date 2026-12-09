# Sound brief: Kin's First Kite

The picture is final: `kinetic render scenes/kin-film`, 41.5 s, 60 fps. The score is cut on a 79.12 BPM grid
(1 beat = 0.758 s, 1 bar = 3.033 s), so that Kin's run (5.2 s) and the kite cut (23.4 s) are six bars apart. The cue
events are in `audio/cues.json`. They are computed from the beat times in `src/lib.rs`; never re-time them by hand.

The soundtrack uses only real recordings: one licensed music track edited to the picture at bar lines, real foley
placed on the picture's cues, and field-recorded ambiences for the one place in the film. Code selects, trims, places,
levels, pans, equalises, time-stretches the music by 2.3 %, pitches by resampling and masters. It never generates a
sound. The bar is a short animated film: warm, close and specific to the place, with every effect caused by something
on screen.

## Sound concept

- **One place.** A rooftop over Old Delhi at dusk, then at night. The air has birds in it, and the city is a murmur
  below. The wind rises when the kites go up. At night the crickets come out over the far city.
- **One music track carries the film.** "Jalandhar" by Kevin MacLeod: sitar, bass and percussion. Its quiet intro
  rises with the picture from black. The groove enters on Kin's run. The music falls to its near-stop for the tugs, and
  the drop lands on the cut. It settles under the night, and its own final downbeat falls on the titles.
- **One palette of materials.** Shoes on concrete (all of Kin's steps, the push-off, the landing and the hops come
  from one recording), paper for the kites, nylon line under tension for the tugs, and one string snapping for the cut.
- **Restraint.** 23 effects in 41.5 s. Nothing sounds the title letters, the stars, the windows lighting or the wave:
  the music carries them.

## Picture map

| t (s) | on screen | cue (kind / id) | sound |
|---|---|---|---|
| 0-1.2 | the world fades up from black | (none) | dusk air and the city murmur fade in; the music's intro rises from -40 dB |
| 2.3 | the title's letters pop in | (none) | the music carries it |
| 5.2-7.2 | Kin runs onto the roof | step / entrance:run:step:n | ten steps on concrete; the groove enters at 5.2 |
| 7.2 | the skid, and the stop | skid / entrance:skid | a shoe skid, peaking as Kin brakes |
| 9.6-11.4 | the wind lifts Kin's scarf | gust / entrance:wind | one gust, with fabric flapping in it |
| 12.75 | Kin jumps | push / throw:jump | the push-off from the run recording |
| 13.05 | the kite leaves Kin's hand | whoosh / throw:kite:launch | paper fluttering away, a little right of centre |
| 13.33 | Kin lands | land / throw:land | the two-footed landing from the same recording |
| 13-27.5 | the camera rises to the kites | (none) | a wind bed recorded while flying a kite |
| 19.0 | the rival kite flies in from the right | whoosh / fight:rival:in | paper fluttering, panned right |
| 20.37 | (bar line) | (none) | the music drops to its near-stop |
| 20.6, 21.6, 22.4, 22.95 | three tugs, then the fling | tug / fight:tug:n, fight:fling | nylon line squeaking taut, louder each time; the wind dips 5 dB under them |
| **23.4** | **Kin's string cuts the rival's** | snap / fight:cut | **a string snapping loose, on the music's drop** (the loudest moment of the film) |
| 24.07, 24.49 | two hops for joy | land / fight:hop:n | light steps, pitched up |
| 27.5-31 | night falls | swell / night:fall | the dusk beds fade out as crickets over the far city fade in; the music settles 6 dB |
| 35.53 | the titles appear | bell / titles:wordmark | the track's final downbeat, decaying under the titles |
| 39.8-41.2 | everything fades to black | fade / titles:out | the crickets and the music's tail fade to silence |

## Licences

The film uses CC0 1.0 and CC BY 4.0 recordings, each licence read on the item's own page. Every one used is in
`audio/CREDITS.md`. The CC BY credits also go in any video description. NonCommercial, NoDerivatives, ShareAlike,
custom, unclear or disputed licences are not allowed, and neither is anything generated. The downloaded recordings in
`audio/assets/` are never committed. Only their manifests are, so anyone can fetch the same files from the listed
`download_url`s and rebuild the mix.

## Decisions

- **Two recordings were rejected after reading their pages.** "20070325.kite.mono.wav" is a kite, the bird, not a
  paper kite. "Breaking Stitches, Stitched Lips, Snapping Thread" carries a man's straining voice.
- **The city murmur is a street recording from Old Delhi, with sellers calling.** It is low-passed at 2.2 kHz and kept
  8 dB down, so no word reads; it is the city below the roof, not a scene in it.
- **The cut uses a guitar string snap.** It is the shortest take in the file (33 dB down within 0.25 s), with no ring,
  so it reads as a line parting.
- **Listening.** These sounds were chosen by measurement alone (levels, onsets, spectra, page descriptions); earshot's
  listening models were not installed. The QA run is clean except for one step at 5.6 s, which sits 1.2 dB under the
  groove's first beats, and two crisp transients inside the music, which are the track's own percussion.

## Rebuilding

From `scenes/kin-film`, with the recordings fetched into `audio/assets/` from the manifests and the real-sound skill's
Python:

```
python -I <skill>/scripts/mix.py --root . --design audio/sounddesign.json --trace out/qa/adds.json
python -I <skill>/scripts/qa.py --root . --design audio/sounddesign.json --cues audio/cues.json --layers
ffmpeg -i out/audio/soundtrack.wav -c:a aac -b:a 256k audio/soundtrack.m4a
```
