<!-- help-ids: operandi.audio.load, operandi.audio.remove, operandi.audio.settings, operandi.anim.waveform ; template: concept ; since: 0.1.0 -->
# Sound on the timeline

Put a WAV file on the timeline to animate to a voice or a piece of music. You see its waveform behind the ruler, hear it when you play, and hear each frame as you drag the time slider. A scene has room for one sound.

## Load a sound

1. Choose **File > Load Audio to Timeline…**.
2. Pick a `.wav` file.

The new sound takes the place of the one already there. **File > Remove Audio from Timeline** takes it off again. Both can be undone, and neither changes the file on your disk.

Operandi reads ordinary uncompressed WAV files, mono or stereo, at any sample rate. If a file isn't one, or is damaged, a message says so and your scene stays as it was.

## Change when and how it plays

Open the [time settings](time-settings.md) with the gear at the timeline's right end. The sound's rows are at the bottom:

| Row | What it does |
|---|---|
| **Load…**, **Remove** | The same as the two entries in the **File** menu. |
| **Start Time** | When the sound begins, written like the timeline's other times. It can lie between two frames, such as 10.5. |
| **Scrub** | Plays a short piece of the sound for each new frame while you drag the time slider. |
| **Mute** | Silences the sound. The waveform stays. |
| **Waveform** | Shows or hides the waveform. It isn't saved with the scene. |

A start outside the scene's range moves to the nearest end of the range. The start is a moment in time, so it stays put when you change the frame rate.

**Start Time**, **Scrub** and **Mute** belong to the timeline. They stay as they are when you load, replace or remove a sound, and each change can be undone.

## Play

Playback starts the sound at the time slider's place and always plays it at its normal speed. The sound follows the picture:

- When the range repeats, the sound goes back with it.
- When you move the time while it plays, the sound moves too.
- Playing backwards plays the sound backwards.
- While playback waits for a simulation, the sound is silent. It carries on in step.

Turn **Play Real Time** off and every frame is shown, however long it takes. The sound can't keep step with that: it starts in the right place and then runs at its own speed.

Playblasts and renders have no sound.

## Drag the time slider

Drag along the ruler to find a word or a beat. Each new frame plays the piece of sound at that frame, always forwards. Stepping, clicking in the ruler and typing a frame are silent.

## Keep the sound with the scene

The scene remembers where the WAV is. It doesn't contain a copy, so keep the two together:

- **Without a project**, keep the scene and the WAV in the same folder, or in folders inside it. You can then move that folder anywhere.
- **With a project set**, a WAV from outside is copied into the project's `references` folder, and you can move the whole project. See [Projects](../interface/projects.md).

## If the sound is missing

The scene still opens, and a message names the missing file:

- **Choose…** picks another file.
- **Not Now** leaves it. You can work and save meanwhile: the scene keeps the link and the settings. Put the WAV back where the message says and open the scene again.

## If you hear nothing

- Check that **Mute** is off, and that the time slider is over the waveform.
- If the computer has no sound output, the status line says so once. Everything else still works.

## Related

- [Time settings](time-settings.md)
- [File menu](../menus/file.md)
