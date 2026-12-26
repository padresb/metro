# Metronome for VioletOS

**Practice timing and layered rhythms.**

Tap the **ⓘ** button at the top right of the main screen for a short guide with examples. Scroll to read more. Tap Back or swipe right from the left edge to return.

<img src="preview.png" width="245" alt="Metronome in Violet Agent Preview"> <img src="guide.png" width="245" alt="First steps in the Metronome guide">

[Download v0.2.0](https://github.com/padresb/metro/releases/tag/v0.2.0) · [VioletOS mission #193](https://github.com/Immortal-Protocols/VioletOS/issues/193)

The two screens above are from the AArch64 build in Violet Agent Preview. All 16 host tests passed. The guide works offline and requires no additional permissions.

## Get started

Tap anywhere on the large tempo tile twice to set the pace. Keep tapping to refine it. Press **Start** to follow the numbered beat marker. The dots beside **Tap tempo** flash on each main click, with a larger flash for accents.

<details><summary>Earlier examples from v0.1.0</summary>

<img src="playing.png" width="295" alt="108 BPM tempo target with the second beat highlighted and a low pulse lit"> <img src="rhythm.png" width="295" alt="Accent pattern, triplet subdivisions and a three-against-two diagram">

</details>

## Set the pulse

- Drag the slider to jump between 20 and 300 BPM. The minus and plus controls change the tempo by one. Tap timing uses the touch-down timestamps. It averages up to eight recent intervals, rejecting bounces and gaps more than 25% from the median. A pause longer than 3.2 seconds starts a new estimate.
- **Rhythm** offers 2–8 beats per bar. Tap a number to cycle through accent, rest and regular. A rest also silences its subdivisions. Choose one click per beat, eighths, triplets or sixteenths.
- Pick **2:3**, **3:2**, **4:3**, **5:3** or **5:4** to add lower clicks. In 3:2, three main beats take the same time as two low clicks. Both lanes start together. The open circles show where the cycle repeats. The dot beside the ratio on the tempo screen marks the low pulse.
- **Haptics only** closes the audio output. Accents use Violet’s press signal. Other hits use a tick. Simultaneous hits share one pulse. Touch signals must be enabled on a phone with a motor.
- **Setlists** keeps three ordered lists of six entries each. Saving includes tempo, accents, subdivision and ratio. Tap an entry to load it. To remove an entry, tap its minus twice. The output mode stays independent of saved patterns.

Changing a playing pattern restarts its cycle. Leaving the app stops playback. The current settings and lists use alternating records in `/data/metro/` so a truncated write leaves the previous version available. Older runtimes without directory support use `/data/metro.a` and `/data/metro.b`.

## Timing

A dedicated worker writes 48 kHz stereo signed 16-bit PCM in 480-frame blocks. Each percussive click lasts 8 ms. The scheduler computes each onset directly from its index, tempo and ratio, rounding to the nearest sample. Each onset stays within half a sample of its ideal position without accumulating rounding error. Haptic deadlines use the same frame offsets.

## Build and test

Place this repository in `apps/metro` inside a Violet Agent Rust workspace. From the workspace root run

```sh
cargo test --offline -p metro
./build metro
```

Use the packaged file from the build so it includes the `audio-out` manifest. No microphone or network access is requested.

The host tests include ten-minute sample-offset checks at all 281 integer tempos, a full ten-minute PCM render at 137 BPM with triplets, split-buffer continuity, ratio alignment, silent mode, tap filtering and setlist recovery. Set `METRO_FRAMES` to an existing absolute directory to capture the 720 × 1600 host-rendered screens during testing.

The AArch64 package passed Violet’s build checks. Host tests exercise generated samples in memory. Speaker latency, interruptions, vibration timing and touch response still need a physical device.

Built by [@padresb](https://github.com/padresb) for [Immortal-Protocols/VioletOS#193](https://github.com/Immortal-Protocols/VioletOS/issues/193).
