//! The hooks the user installed for keeping (spec/hooks.md): executables
//! in the folder macOS gives a sandboxed app for user scripts, run through
//! `NSUserUnixTask`, as the user and outside the sandbox.
#![allow(unsafe_code)]

use std::io::{Read, Write};
use std::os::fd::{IntoRawFd, OwnedFd};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::AllocAnyThread;
use objc2_foundation::{
    NSArray, NSError, NSFileHandle, NSFileManager, NSSearchPathDirectory, NSSearchPathDomainMask,
    NSString, NSURL, NSUserUnixTask,
};

/// `~/Library/Application Scripts/dev.corporis.hepatis`, made if missing.
/// A bare binary outside its bundle has no folder of its own from macOS;
/// it uses the same path under the home folder.
pub fn folder() -> PathBuf {
    let manager = NSFileManager::defaultManager();
    let url = manager.URLForDirectory_inDomain_appropriateForURL_create_error(
        NSSearchPathDirectory::ApplicationScriptsDirectory,
        NSSearchPathDomainMask::UserDomainMask,
        None,
        true,
    );
    if let Some(path) = url.ok().and_then(|url| url.path()) {
        return PathBuf::from(path.to_string());
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    home.join("Library/Application Scripts").join(crate::BUNDLE_ID)
}

/// The hooks there, by name, in the order they run: executable files whose
/// names do not start with a dot.
pub fn list(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| {
            entry.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}

/// How one run went.
#[derive(Debug, Default)]
pub struct Ran {
    pub exited_ok: bool,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a hook with `input` on its standard input and waits for it, at most
/// `timeout`. Blocks: call it off the main thread.
pub fn run(hook: &Path, input: Vec<u8>, timeout: Duration) -> Ran {
    match start(hook, input, timeout) {
        Ok(ran) => ran,
        Err(message) => Ran { stderr: message, ..Ran::default() },
    }
}

fn start(hook: &Path, input: Vec<u8>, timeout: Duration) -> Result<Ran, String> {
    let (stdin_child, mut stdin_ours) = std::io::pipe().map_err(|e| e.to_string())?;
    let (stdout_ours, stdout_child) = std::io::pipe().map_err(|e| e.to_string())?;
    let (stderr_ours, stderr_child) = std::io::pipe().map_err(|e| e.to_string())?;
    let child_ends: [OwnedFd; 3] = [stdin_child.into(), stdout_child.into(), stderr_child.into()];

    let url = NSURL::fileURLWithPath(&NSString::from_str(&hook.to_string_lossy()));
    let task = NSUserUnixTask::initWithURL_error(NSUserUnixTask::alloc(), &url)
        .map_err(|error| error.localizedDescription().to_string())?;
    // The handles own the hook's ends: the task closes them once it has
    // handed them on, or they close when the task goes.
    let handle = |fd: OwnedFd| {
        NSFileHandle::initWithFileDescriptor_closeOnDealloc(
            NSFileHandle::alloc(),
            fd.into_raw_fd(),
            true,
        )
    };
    let [stdin_end, stdout_end, stderr_end] = child_ends;
    task.setStandardInput(Some(&handle(stdin_end)));
    task.setStandardOutput(Some(&handle(stdout_end)));
    task.setStandardError(Some(&handle(stderr_end)));

    // Read and write beside the hook, so that a full pipe never stalls it.
    let reader = |mut pipe: std::io::PipeReader| {
        std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = pipe.read_to_end(&mut text);
            String::from_utf8_lossy(&text).into_owned()
        })
    };
    let stdout = reader(stdout_ours);
    let stderr = reader(stderr_ours);
    std::thread::spawn(move || {
        // A hook that does not read its input makes this fail; that is its
        // own business. SIGPIPE is ignored in Rust programs.
        let _ = stdin_ours.write_all(&input);
    });

    let (done, finished) = mpsc::channel::<bool>();
    let handler = RcBlock::new(move |error: *mut NSError| {
        let _ = done.send(error.is_null());
    });
    let arguments = NSArray::<NSString>::new();
    // SAFETY: the handler is a live block for the duration of the call, and
    // the task copies it; the arguments are an empty array of strings.
    unsafe {
        task.executeWithArguments_completionHandler(Some(&arguments), RcBlock::as_ptr(&handler))
    };
    let ended = finished.recv_timeout(timeout);
    // The hook has ended or is given up on: whatever is left of its ends
    // here closes with the task, so the readers see the end once the hook's
    // own copies close too.
    drop(task);
    let Ok(exited_ok) = ended else {
        // Still running: its pipes stay open; the readers end with it.
        return Ok(Ran { timed_out: true, ..Ran::default() });
    };
    Ok(Ran {
        exited_ok,
        timed_out: false,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder_with(scripts: &[(&str, &str, u32)]) -> PathBuf {
        let first = scripts.first().map_or("", |(name, _, _)| *name);
        let dir =
            std::env::temp_dir().join(format!("hepatis-hooks-{}-{first}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, body, mode) in scripts {
            let path = dir.join(name);
            std::fs::write(&path, body).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(*mode)).unwrap();
        }
        dir
    }

    #[test]
    fn hooks_are_the_executables_in_name_order() {
        let dir = folder_with(&[
            ("b", "#!/bin/sh\n", 0o755),
            ("a", "#!/bin/sh\n", 0o700),
            ("notes.txt", "", 0o644),
            (".hidden", "#!/bin/sh\n", 0o755),
        ]);
        assert_eq!(list(&dir), ["a", "b"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_hook_reads_its_input_and_its_answer_is_read() {
        let dir = folder_with(&[
            ("echo", "#!/bin/sh\ncat\n", 0o755),
            ("later", "#!/bin/sh\necho working\necho retry\nexit 1\n", 0o755),
            ("broken", "#!/bin/sh\necho 'no token' >&2\nexit 2\n", 0o755),
        ]);
        let second = Duration::from_secs(10);
        let ran = run(&dir.join("echo"), b"{\"version\":1}".to_vec(), second);
        assert!(ran.exited_ok, "{ran:?}");
        assert_eq!(ran.stdout, "{\"version\":1}");
        let ran = run(&dir.join("later"), Vec::new(), second);
        assert!(!ran.exited_ok);
        assert_eq!(ran.stdout, "working\nretry\n");
        let ran = run(&dir.join("broken"), Vec::new(), second);
        assert!(!ran.exited_ok);
        assert_eq!(ran.stderr.trim(), "no token");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_hook_that_takes_too_long_is_given_up_on() {
        let dir = folder_with(&[("slow", "#!/bin/sh\nsleep 5\n", 0o755)]);
        let ran = run(&dir.join("slow"), Vec::new(), Duration::from_millis(300));
        assert!(ran.timed_out && !ran.exited_ok);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_large_input_does_not_stall() {
        let dir = folder_with(&[("count", "#!/bin/sh\nwc -c | tr -d ' '\n", 0o755)]);
        let ran = run(&dir.join("count"), vec![b'x'; 4_000_000], Duration::from_secs(20));
        assert_eq!(ran.stdout.trim(), "4000000", "{ran:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
