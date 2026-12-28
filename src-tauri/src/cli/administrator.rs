//! Runs a short shell script as an administrator, once macOS has asked the
//! person to allow it in Compose's name.

use std::ffi::{c_char, c_void, CStr, CString, OsStr};
use std::fs::File;
use std::io::Read;
use std::os::fd::FromRawFd;
use std::os::unix::ffi::OsStrExt;

type AuthorizationRef = *mut c_void;

/// `AuthorizationItem` in Security.framework.
#[repr(C)]
struct Item {
    name: *const c_char,
    value_length: usize,
    value: *const c_void,
    flags: u32,
}

/// `AuthorizationItemSet` in Security.framework.
#[repr(C)]
struct ItemSet {
    count: u32,
    items: *const Item,
}

#[link(name = "Security", kind = "framework")]
extern "C" {
    fn AuthorizationCreate(
        rights: *const ItemSet,
        environment: *const ItemSet,
        flags: u32,
        out: *mut AuthorizationRef,
    ) -> i32;
    fn AuthorizationFree(authorization: AuthorizationRef, flags: u32) -> i32;
}

type Execute = unsafe extern "C" fn(
    AuthorizationRef,
    *const c_char,
    u32,
    *const *mut c_char,
    *mut *mut libc::FILE,
) -> i32;

const RIGHT_TO_RUN_AS_ROOT: &CStr = c"system.privilege.admin";
const PROMPT: &CStr = c"prompt";
const INTERACTION_ALLOWED: u32 = 1;
const EXTEND_RIGHTS: u32 = 1 << 1;
const DESTROY_RIGHTS: u32 = 1 << 3;
const PRE_AUTHORIZE: u32 = 1 << 4;
const CANCELED: i32 = -60006;

/// The most a script may say back.
const OUTPUT_LIMIT: u64 = 4096;
const DONE: &str = "done";

/// The person's permission, given up again on drop.
struct Permission(AuthorizationRef);

impl Permission {
    /// Ask for it, with `prompt` as the reason macOS shows.
    fn ask(prompt: &str) -> Result<Self, String> {
        let right = Item {
            name: RIGHT_TO_RUN_AS_ROOT.as_ptr(),
            value_length: 0,
            value: std::ptr::null(),
            flags: 0,
        };
        let reason = Item {
            name: PROMPT.as_ptr(),
            value_length: prompt.len(),
            value: prompt.as_ptr().cast(),
            flags: 0,
        };
        let (rights, environment) = (
            ItemSet {
                count: 1,
                items: &right,
            },
            ItemSet {
                count: 1,
                items: &reason,
            },
        );
        let mut permission = std::ptr::null_mut();
        // SAFETY: both sets, and the strings they point at, outlive the call.
        let status = unsafe {
            AuthorizationCreate(
                &rights,
                &environment,
                INTERACTION_ALLOWED | EXTEND_RIGHTS | PRE_AUTHORIZE,
                &mut permission,
            )
        };
        match status {
            0 => Ok(Self(permission)),
            CANCELED => Err("permission was not given".to_owned()),
            other => Err(format!("macOS did not give permission (error {other})")),
        }
    }
}

impl Drop for Permission {
    fn drop(&mut self) {
        // SAFETY: made by AuthorizationCreate and freed once.
        unsafe { AuthorizationFree(self.0, DESTROY_RIGHTS) };
    }
}

/// Deprecated, with nothing in its place short of an installed root helper.
/// Looked up at run time so that Compose still opens on a macOS without it.
fn execute_with_privileges() -> Option<Execute> {
    // SAFETY: the name is a C string, and the type is the function's own.
    unsafe {
        let found = libc::dlsym(
            libc::RTLD_DEFAULT,
            c"AuthorizationExecuteWithPrivileges".as_ptr(),
        );
        (!found.is_null()).then(|| std::mem::transmute::<*mut c_void, Execute>(found))
    }
}

/// What `/bin/sh` is given to run `script`, with `args` as `$1` onwards. It
/// says its process id first and `done` last. `-p` keeps it from taking
/// functions from the environment, and from giving up root.
fn shell_arguments(script: &str, args: &[&OsStr]) -> Result<Vec<CString>, String> {
    let script = format!("echo $$; exec 2>&1; umask 022; {script} && echo {DONE}");
    let fixed = ["-p", "-c", &script, "sh"].map(str::as_bytes);
    fixed
        .into_iter()
        .chain(args.iter().map(|arg| arg.as_bytes()))
        .map(|arg| CString::new(arg).map_err(|_| "a path holds a zero byte".to_owned()))
        .collect()
}

/// The process id a script began with, and how it went.
fn read_outcome(output: &str) -> (Option<libc::pid_t>, Result<(), String>) {
    let (first, rest) = output.split_once('\n').unwrap_or((output, ""));
    let result = match rest.trim() {
        message if message.lines().last() == Some(DONE) => Ok(()),
        "" => Err("the change could not be made".to_owned()),
        message => Err(message.to_owned()),
    };
    (first.parse().ok(), result)
}

/// Run `script`, fixed text that names its tools by full path, as an
/// administrator. `prompt` tells the person what for.
pub(super) fn run(prompt: &str, script: &'static str, args: &[&OsStr]) -> Result<(), String> {
    let execute = execute_with_privileges()
        .ok_or("this macOS does not let Compose ask for an administrator")?;
    let args = shell_arguments(script, args)?;
    let mut pointers: Vec<*mut c_char> = args.iter().map(|arg| arg.as_ptr().cast_mut()).collect();
    pointers.push(std::ptr::null_mut());

    let permission = Permission::ask(prompt)?;
    let mut pipe = std::ptr::null_mut();
    // SAFETY: `pointers` ends in null and its strings are alive in `args`.
    let status = unsafe {
        execute(
            permission.0,
            c"/bin/sh".as_ptr(),
            0,
            pointers.as_ptr(),
            &mut pipe,
        )
    };
    if status != 0 || pipe.is_null() {
        return Err(format!("macOS could not make the change (error {status})"));
    }
    // SAFETY: the stream is open and ours; the copy of its descriptor is owned by `File`.
    let output = unsafe {
        let copy = libc::dup(libc::fileno(pipe));
        libc::fclose(pipe);
        if copy < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        File::from_raw_fd(copy)
    };
    let mut said = Vec::new();
    output
        .take(OUTPUT_LIMIT)
        .read_to_end(&mut said)
        .map_err(|error| error.to_string())?;
    let (pid, result) = read_outcome(&String::from_utf8_lossy(&said));
    if let Some(pid) = pid.filter(|pid| *pid > 0) {
        // SAFETY: collects our own finished child, and no other.
        unsafe { libc::waitpid(pid, std::ptr::null_mut(), 0) };
    }
    result
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Run `script` just as `run` would, but as the person running the tests.
    pub fn run_without_permission(script: &str, args: &[&OsStr]) -> Result<(), String> {
        let args = shell_arguments(script, args).unwrap();
        let output = std::process::Command::new("/bin/sh")
            .args(args.iter().map(|arg| OsStr::from_bytes(arg.as_bytes())))
            .output()
            .unwrap();
        let (pid, result) = read_outcome(&String::from_utf8(output.stdout).unwrap());
        assert!(pid.is_some_and(|pid| pid > 0));
        result
    }

    #[test]
    fn a_script_that_fails_says_why() {
        assert_eq!(
            run_without_permission("/bin/test \"$1\" = a", &[OsStr::new("a")]),
            Ok(())
        );
        assert_eq!(
            run_without_permission("/usr/bin/false", &[]),
            Err("the change could not be made".to_owned())
        );
        let gone = run_without_permission("/bin/rm \"$1\"", &[OsStr::new("/nowhere/at all")]);
        assert!(gone.unwrap_err().contains("/nowhere/at all: No such file"));
    }

    #[test]
    fn a_script_cut_short_did_not_work() {
        for output in ["", "12", "12\n", "12\nnot done"] {
            assert!(read_outcome(output).1.is_err(), "{output:?}");
        }
    }

    #[test]
    #[ignore = "macOS asks the person at the screen to allow it"]
    fn root_writes_where_the_person_may_not() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let locked = root.path().join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        let folder = locked.join("made");
        assert!(std::fs::create_dir(&folder).is_err());

        let script = r#"/bin/mkdir "$1" && /usr/bin/stat -f "owner %u" "$1" && /bin/rmdir "$1" && /bin/chmod 755 "$2""#;
        assert_eq!(
            run(
                "Compose is testing this prompt.",
                script,
                &[folder.as_os_str(), locked.as_os_str()]
            ),
            Ok(())
        );
        assert_eq!(
            std::fs::metadata(&locked).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }

    #[test]
    fn macos_still_has_the_call_this_rests_on() {
        assert!(execute_with_privileges().is_some());
    }
}
