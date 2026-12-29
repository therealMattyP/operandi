## What's new

- **Sound on the timeline:** **File > Load Audio to Timeline…** puts a WAV file on the timeline. You see its waveform behind the ruler, hear it in step with playback, and hear each frame as you drag the time slider.
- **Start Time**, **Scrub**, **Mute** and **Waveform** are at the bottom of the timeline's settings (the gear).
- The sound is saved with the scene. Move the folder that holds both and the scene still finds it. If the file is missing, a message says which one and offers to choose another.

## Build log

- Timeline sound, all three stages of the spec v1 (TA-01..61, branch timeline-audio-clip). Core: `anim/timeline_audio.rs` (the link, settings, finding the file), `anim/wav_sound.rs` (samples and peaks), `operandi.audio.*`, `timeline_audio.feature`. App: `anim/sound/` (see the area README), `operandi.anim.waveform`. TA-40..43 (the sound follows a repeating range and a changed time) are our own choices, kept in `Follower::frame`. New dependencies `hound` and, on macOS and Windows, `cpal` (both Apache-2.0); Linux loads the system's ALSA. Tests: `tests/timeline_audio.rs`, `anim/sound/*` tests, `timeline_audio_ui_tests.rs`. Played and scrubbed in the running app on Linux with the output recorded; not yet heard by a person, and not run on macOS or Windows.
