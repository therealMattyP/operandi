<!-- help-ids: operandi.update.check ; template: concept ; since: 0.1.2 -->
# Updates

Operandi can check for a newer build, download it and install it for you,
so you don't have to replace the app by hand every time a new build comes
out. It always asks first, and it never touches your preferences, layouts,
kits or scenes: only the app itself is replaced.

## Checking for a newer build

Operandi checks when it starts (if **Check for Updates on Launch** is on), and
whenever you choose **Help > Check for Updates**. It follows the channel you
pick in **Preferences > Defaults > Application > Updates**:

- **Release**: published versions.
- **Test**: the test build, rebuilt from the newest code.

When there's something newer, **Update Available** says what you have and
what's new. **Skip This Build** stops the launch check from offering that
build again (Help > Check for Updates still shows it).

## Installing an update

With **Install Updates** on (the default):

1. Click **OK** on **Update Available**. The download starts, and a small
   window shows how far it has got. You can keep working: drag the window out
   of the way, or click **Hide** and the status line counts instead (**Help >
   Check for Updates** shows the window again). **Cancel** stops the download
   and changes nothing.
2. Operandi checks that the file is the one published on GitHub, byte for
   byte, then unpacks it. On a Mac it also checks the app's signature.
3. **Update Ready** asks what to do next:
   - **OK** restarts Operandi now. Scenes with unsaved changes ask to be
     saved first, as when you quit. Cancel there and Operandi keeps running;
     the update then waits for your next quit.
   - **Cancel** keeps working. The update installs the next time you quit.
4. Once Operandi has closed, the new copy takes the old one's place (in the
   same folder) and, after a restart, opens. The status line then says
   Operandi was updated.

On Windows, if Operandi is in a folder only an administrator may change (such
as Program Files), Windows asks whether to allow the change once Operandi
starts closing. Answer **Yes** and the update installs. Answer **No** and the
old copy stays.

If anything goes wrong, the old copy is put back and the next launch says
what happened. Help > Check for Updates offers the update again.

**Tip:** test builds on a Mac carry their build in the app's name (for
example "Operandi Test Build 1a2b3c4d"). An update renames the app to the new
build's name, so the name always matches what you're running.

## When Operandi can't install it itself

Operandi then opens the download in your browser instead, as it does with
**Install Updates** off, and a message says why. That happens when:

- On a Mac or Linux, Operandi can't write to the folder it's in. Move
  Operandi to a folder you own.
- On a Mac, macOS is running Operandi from a temporary place because it was
  opened straight from Downloads. Move it into Applications and open it from
  there.
- On Linux, Operandi isn't running as the AppImage.
- It's a copy you built yourself.

## Only telling you

Turn **Install Updates** off in **Preferences > Defaults > Application >
Updates** if you'd rather install by hand. **OK** on **Update Available**
then downloads a test build's file in your browser, or opens a release's
download page, and Operandi changes nothing itself.

## Related

- [Help menu](../menus/help.md)
- [Preferences](../panels/preferences.md)
