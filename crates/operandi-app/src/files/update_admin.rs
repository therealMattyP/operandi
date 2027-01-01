//! Updating a Windows copy in a folder only an administrator may change,
//! such as Program Files (Jason, 2026-12-31: updates "just download the
//! zip"). Two scripts, both started as Operandi quits:
//!
//! - `outer_script` runs as the person. It starts the inner one through
//!   Windows' own permission question, turns its exit code into the report
//!   for the next launch, and reopens Operandi. Reopening from here matters:
//!   started by the inner one, Operandi would run as administrator.
//! - `inner_script` runs as administrator and does the swap. The download
//!   sits in a folder any of the person's programs can write to, so nothing
//!   there is trusted: the script travels on the command line instead of in
//!   a file, and it copies the zip into a new folder beside Operandi,
//!   checks that copy's SHA-256 again and unpacks it there. Unpacked there,
//!   the new files also get Program Files' own permissions.
use super::update_install::{Staged, WINDOWS_MOVE_TRIES, ps_quote};
use std::path::Path;

/// The administrator's part, one exit code per way it can end:
/// `outer_script` words them.
pub(super) fn inner_script(staged: &Staged, pid: u32) -> String {
    format!(
        r#"$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$env:PSModulePath = Join-Path $PSHOME 'Modules'
$target = {target}
$id = [Guid]::NewGuid().ToString('N')
$temp = $target + '.update-' + $id
$backup = $target + '.previous-' + $id
$code = 10
try {{
    [void][IO.Directory]::CreateDirectory($temp)
    $zip = Join-Path $temp 'update.zip'
    [IO.File]::Copy({zip}, $zip)
    $code = 11
    $stream = [IO.File]::OpenRead($zip)
    try {{ $hash = [Security.Cryptography.SHA256]::Create().ComputeHash($stream) }} finally {{ $stream.Dispose() }}
    if ([BitConverter]::ToString($hash).Replace('-', '') -ne {sha256}) {{ throw 'checksum' }}
    $code = 12
    $new = Join-Path $temp 'new'
    [void][IO.Directory]::CreateDirectory($new)
    & (Join-Path ([Environment]::SystemDirectory) 'tar.exe') -xf $zip -C $new
    if ($LASTEXITCODE -ne 0) {{ throw 'tar' }}
    if (-not [IO.File]::Exists((Join-Path $new 'Operandi.exe'))) {{
        $new = @([IO.Directory]::GetDirectories($new) | Where-Object {{ [IO.File]::Exists((Join-Path $_ 'Operandi.exe')) }})[0]
        if (-not $new) {{ throw 'no exe' }}
    }}
    $code = 13
    try {{ Wait-Process -Id {pid} -Timeout 120 -ErrorAction SilentlyContinue }} catch {{}}
    for ($i = 1; ; $i++) {{
        try {{ [IO.Directory]::Move($target, $backup); break }}
        catch {{ if ($i -ge {tries}) {{ throw }}; Start-Sleep -Milliseconds 500 }}
    }}
    $code = 14
    try {{ [IO.Directory]::Move($new, $target) }}
    catch {{ [IO.Directory]::Move($backup, $target); throw }}
    $code = 0
}} catch {{}}
$done = @($temp)
if ($code -eq 0) {{
    # Also what an earlier update couldn't delete: a program from the old
    # copy that was still running then (an AI app's connection).
    try {{ $done += [IO.Directory]::GetDirectories([IO.Path]::GetDirectoryName($target), [IO.Path]::GetFileName($target) + '.previous-*') }} catch {{}}
}}
foreach ($old in $done) {{ try {{ [IO.Directory]::Delete($old, $true) }} catch {{}} }}
exit $code
"#,
        target = ps_quote(&staged.place.path),
        zip = ps_quote(&staged.new),
        sha256 = ps_quote(Path::new(&staged.sha256)),
        tries = WINDOWS_MOVE_TRIES,
    )
}

/// The person's part: asks Windows, reports, reopens.
pub(super) fn outer_script(staged: &Staged, pid: u32, relaunch: bool, result: &Path) -> String {
    format!(
        r#"# Written by Operandi to install an update once it has quit
# (crates/operandi-app/src/files/update_admin.rs).
$ErrorActionPreference = 'Stop'
$target = {target}
$result = {result}
$work = {work}
$inner = @'
{inner}'@
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($inner))
# Asked at once, while Operandi is still closing: Windows shows the question
# in front only for a program the person was just using.
try {{
    $admin = Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -Verb RunAs -WindowStyle Hidden -PassThru -ArgumentList '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-EncodedCommand', $encoded
    $admin.WaitForExit()
    $code = $admin.ExitCode
}} catch {{ $code = -1 }}
try {{ Wait-Process -Id {pid} -Timeout 120 -ErrorAction SilentlyContinue }} catch {{}}
$why = switch ($code) {{
    -1 {{ 'Windows didn''t get permission to change the folder Operandi is in' }}
    10 {{ 'the download couldn''t be copied beside Operandi (is the disk full?)' }}
    11 {{ 'the download changed after it was checked' }}
    12 {{ 'the download couldn''t be unpacked' }}
    13 {{ 'something is still using the old copy. Close every Operandi window and anything open in its folder' }}
    14 {{ 'the new copy couldn''t be moved in' }}
    default {{ 'the installer stopped early (' + $code + ')' }}
}}
$line = if ($code -eq 0) {{ 'ok ' + $target }} else {{ 'failed ' + $why }}
Set-Content -Encoding UTF8 -LiteralPath $result -Value $line
Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
if ({relaunch}) {{ Start-Process -FilePath (Join-Path $target 'Operandi.exe') }}
"#,
        target = ps_quote(&staged.place.path),
        result = ps_quote(result),
        work = ps_quote(&staged.work),
        inner = inner_script(staged, pid),
        relaunch = if relaunch { "$true" } else { "$false" },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update_check::Platform;
    use crate::update_install::Place;
    use std::path::PathBuf;

    /// The longest command line Windows starts a program with.
    const WINDOWS_COMMAND_LIMIT: usize = 32_767;

    fn staged(target: PathBuf, zip: PathBuf, sha256: String, work: PathBuf) -> Staged {
        Staged {
            place: Place {
                platform: Platform::Windows,
                path: target.clone(),
                admin: true,
            },
            new: zip,
            sha256,
            final_path: target,
            work,
        }
    }

    #[test]
    fn the_scripts_quote_paths_and_fit_a_command_line() {
        let long = "x".repeat(240);
        let s = staged(
            format!("C:/Op's/{long}").into(),
            format!("C:/data/{long}/f.zip").into(),
            "ab".repeat(32),
            "C:/data/Updates/x".into(),
        );
        let inner = inner_script(&s, 7);
        assert!(inner.contains("$target = 'C:/Op''s/"), "{inner}");
        assert!(inner.contains(&"ab".repeat(32)));
        // UTF-16, then base64: 8 characters for every 3 of the script's.
        assert!(inner.len() * 8 / 3 + 200 < WINDOWS_COMMAND_LIMIT);
        let outer = outer_script(&s, 7, true, Path::new("C:/data/Updates/last-install.txt"));
        assert!(outer.contains("-Verb RunAs"));
        assert!(outer.contains("if ($true) { Start-Process"));
        // Nothing the administrator runs is read from the person's folder.
        assert!(!inner.contains("install.ps1") && !inner.contains("Updates/x"));
    }

    /// Runs the administrator's part for real, on a pretend Operandi in a
    /// folder this test may write to (so Windows needn't ask).
    #[cfg(windows)]
    #[test]
    fn the_administrators_part_swaps_or_leaves_the_old_copy() {
        use crate::update_install::sha256_hex;
        use std::fs;
        use std::process::Command;
        let root = std::env::temp_dir().join(format!("operandi-admin-é-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let target = root.join("Program Files").join("Operandi's");
        let packed = root.join("pack").join("Operandi new");
        fs::create_dir_all(&target).unwrap();
        fs::create_dir_all(&packed).unwrap();
        fs::write(target.join("Operandi.exe"), "old").unwrap();
        fs::write(packed.join("Operandi.exe"), "new").unwrap();
        let zip = root.join("f.zip");
        let tar = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32/tar.exe");
        let zipped = Command::new(tar)
            .args(["-a", "-c", "-f"])
            .arg(&zip)
            .arg("-C")
            .arg(root.join("pack"))
            .arg("Operandi new")
            .status();
        assert!(zipped.unwrap().success());
        let left = target.with_file_name("Operandi's.previous-1");
        let run = |sha256: String| {
            // A process that has already ended: nothing to wait for.
            let mut gone = Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
            let pid = gone.id();
            gone.wait().unwrap();
            let s = staged(target.clone(), zip.clone(), sha256, root.join("work"));
            let script = root.join("inner.ps1");
            fs::write(&script, format!("\u{feff}{}", inner_script(&s, pid))).unwrap();
            let status = Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy"])
                .args(["Bypass", "-File"])
                .arg(&script)
                .status();
            let _ = fs::remove_file(&script);
            let beside = fs::read_dir(target.parent().unwrap()).unwrap().count();
            assert_eq!(beside, 1, "nothing is left beside Operandi");
            let exe = fs::read_to_string(target.join("Operandi.exe")).unwrap();
            (status.unwrap().code(), exe)
        };
        assert_eq!(run("0".repeat(64)), (Some(11), "old".into()));
        let sha256 = sha256_hex(&zip).unwrap();
        // What an earlier update left behind goes with the next one.
        fs::create_dir_all(&left).unwrap();
        assert_eq!(run(sha256), (Some(0), "new".into()));
        let _ = fs::remove_dir_all(&root);
    }
}
