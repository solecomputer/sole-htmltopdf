use std::path::Path;

use crate::contracts::Error;

#[cfg(unix)]
const MAX_LINKS: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Plan {
    #[cfg(unix)]
    Replace {
        mode: Option<u32>,
        object: Option<FileIdentity>,
    },

    #[cfg(not(unix))]
    Replace { mode: Option<u32> },

    #[cfg(unix)]
    WriteThrough { device: u64, inode: u64 },
}

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileIdentity {
    device: u64,
    inode: u64,
}

#[cfg(unix)]
fn refusal(path: &Path, cause: impl Into<String>) -> Error {
    Error::OutputUnwritable {
        path: path.display().to_string(),
        cause: cause.into(),
    }
}

#[cfg(unix)]
pub(crate) fn plan(path: &Path) -> Result<Plan, Error> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};

    let mut current = path.to_path_buf();
    let mut links = 0_usize;
    loop {
        if let Some(descriptor) = descriptor_name(&current) {
            return classify_descriptor(path, &current, &descriptor);
        }
        let metadata = match std::fs::symlink_metadata(&current) {
            Ok(metadata) => metadata,

            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Plan::Replace {
                    mode: None,
                    object: None,
                });
            }
            Err(error) => {
                return Err(refusal(
                    path,
                    format!("the name cannot be examined: {error}"),
                ));
            }
        };
        let kind = metadata.file_type();
        if kind.is_symlink() {
            links += 1;
            if links > MAX_LINKS {
                return Err(refusal(path, "the name chains through too many links"));
            }
            let target = std::fs::read_link(&current)
                .map_err(|error| refusal(path, format!("the link cannot be read: {error}")))?;
            current = match current.parent() {
                Some(parent) if !target.is_absolute() => parent.join(target),
                _ => target,
            };
            continue;
        }
        if kind.is_file() {
            let mode = (links == 0).then(|| metadata.permissions().mode() & 0o777);
            let object = Some(FileIdentity {
                device: metadata.dev(),
                inode: metadata.ino(),
            });
            return Ok(Plan::Replace { mode, object });
        }
        if kind.is_char_device() && is_null_device(metadata.rdev()) {
            if links > 0 {
                return Err(refusal(
                    path,
                    "it is a link to the null device; the null device is written to only \
                     by its own name",
                ));
            }
            return Ok(Plan::WriteThrough {
                device: metadata.dev(),
                inode: metadata.ino(),
            });
        }
        if kind.is_char_device() {
            return Err(refusal(
                path,
                "it is a character device other than the null device, which is not written to",
            ));
        }
        if kind.is_fifo() {
            return Err(refusal(
                path,
                "it is a named pipe. Give `-` to write to standard output, or redirect standard \
                 output into the pipe",
            ));
        }
        if kind.is_dir() {
            return Err(refusal(path, "it is a directory"));
        }

        return Err(refusal(
            path,
            "it is neither a regular file nor the null device",
        ));
    }
}

#[cfg(not(unix))]
pub(crate) fn plan(_path: &Path) -> Result<Plan, Error> {
    Ok(Plan::Replace { mode: None })
}

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenAccess {
    ReadOnly,
    WriteOnly,
    ReadWrite,
}

#[cfg(unix)]
fn open_access(descriptor: &DescriptorName) -> Option<OpenAccess> {
    const ACCESS_MODE: u32 = 0o3;
    const READ_ONLY: u32 = 0;
    const WRITE_ONLY: u32 = 1;
    const READ_WRITE: u32 = 2;

    let text = std::fs::read_to_string(format!("/proc/self/fdinfo/{}", descriptor.number)).ok()?;
    let flags = text.lines().find_map(|line| line.strip_prefix("flags:"))?;
    let bits = u32::from_str_radix(flags.trim(), 8).ok()?;
    match bits & ACCESS_MODE {
        READ_ONLY => Some(OpenAccess::ReadOnly),
        WRITE_ONLY => Some(OpenAccess::WriteOnly),
        READ_WRITE => Some(OpenAccess::ReadWrite),
        _ => None,
    }
}

#[cfg(unix)]
struct DescriptorName {
    process: String,
    number: String,
}

#[cfg(unix)]
fn descriptor_name(path: &Path) -> Option<DescriptorName> {
    let parent = path.parent()?;
    let number = path.file_name()?.to_str()?;
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let resolved = std::fs::canonicalize(parent).ok()?;
    let rest = resolved.strip_prefix("/proc").ok()?;
    let segments: Vec<&str> = rest.iter().filter_map(|part| part.to_str()).collect();
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let process = match segments.as_slice() {
        [process, "fd"] if digits(process) => *process,
        [process, "task", thread, "fd"] if digits(process) && digits(thread) => *process,
        _ => return None,
    };
    Some(DescriptorName {
        process: process.to_owned(),
        number: number.to_owned(),
    })
}

#[cfg(unix)]
fn classify_descriptor(
    path: &Path,
    current: &Path,
    descriptor: &DescriptorName,
) -> Result<Plan, Error> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};

    if descriptor.process != std::process::id().to_string() {
        return Err(refusal(
            path,
            "the name reaches another process's file descriptor, which is not a file to write",
        ));
    }
    if matches!(descriptor.number.as_str(), "0" | "1" | "2") {
        return Err(refusal(
            path,
            "the name reaches one of this program's standard descriptors. To write the PDF \
             to standard output, give `-` as the output",
        ));
    }

    let metadata = std::fs::metadata(current)
        .map_err(|error| refusal(path, format!("the descriptor cannot be examined: {error}")))?;
    let kind = metadata.file_type();
    let through = Plan::WriteThrough {
        device: metadata.dev(),
        inode: metadata.ino(),
    };
    if kind.is_char_device() && is_null_device(metadata.rdev()) {
        return Ok(through);
    }
    if kind.is_fifo() {
        return match open_access(descriptor) {
            Some(OpenAccess::WriteOnly) => Ok(through),
            Some(OpenAccess::ReadOnly) => Err(refusal(
                path,
                "the descriptor is a pipe open for reading only, so the PDF cannot be written to it",
            )),
            Some(OpenAccess::ReadWrite) => Err(refusal(
                path,
                "the descriptor is a pipe open for reading as well as writing, so the PDF is \
                 refused: this program would be its only reader",
            )),
            None => Err(refusal(
                path,
                "the descriptor's access mode cannot be read, so it is refused",
            )),
        };
    }
    Err(refusal(
        path,
        "the descriptor is neither a pipe nor the null device, so it is not written to",
    ))
}

#[cfg(unix)]
fn is_null_device(rdev: u64) -> bool {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};

    std::fs::metadata("/dev/null")
        .is_ok_and(|null| null.file_type().is_char_device() && null.rdev() == rdev)
}

#[cfg(unix)]
pub(crate) fn write_through(path: &Path, bytes: &[u8], planned: Plan) -> Result<(), Error> {
    use std::io::Write;
    use std::os::unix::fs::MetadataExt;

    let Plan::WriteThrough { device, inode } = planned else {
        return Err(refusal(path, "it was not planned as written through"));
    };
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|error| refusal(path, error.to_string()))?;
    let opened = file
        .metadata()
        .map_err(|error| refusal(path, error.to_string()))?;
    if opened.dev() != device || opened.ino() != inode {
        return Err(refusal(
            path,
            "the name changed to another object before it was opened",
        ));
    }
    file.write_all(bytes)
        .map_err(|error| refusal(path, error.to_string()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_descriptor_name_is_recognised_by_where_it_points() {
        let own = std::process::id().to_string();
        let found = descriptor_name(Path::new(&format!("/proc/{own}/fd/1")))
            .expect("the own standard output is a descriptor name");
        assert_eq!(found.process, own);
        assert_eq!(found.number, "1");
        assert!(descriptor_name(Path::new("/proc/self/status")).is_none());
        assert!(descriptor_name(Path::new("/tmp/out.pdf")).is_none());
    }

    #[test]
    fn a_link_to_standard_output_is_refused_as_a_descriptor() {
        let error = plan(Path::new("/dev/stdout")).expect_err("refused");
        assert!(matches!(error, Error::OutputUnwritable { .. }));
    }

    #[test]
    fn the_null_device_by_name_is_planned_as_written_through() {
        assert!(matches!(
            plan(Path::new("/dev/null")).expect("plan"),
            Plan::WriteThrough { .. }
        ));
    }

    #[test]
    fn a_file_swapped_for_another_of_the_same_mode_changes_the_plan() {
        let dir = std::env::temp_dir().join(format!("sole-destination-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create the scratch directory");
        let target = dir.join("out.pdf");
        let other = dir.join("other.pdf");
        std::fs::write(&target, b"old").expect("write the target");
        std::fs::write(&other, b"new").expect("write the replacement");
        let classified = plan(&target).expect("plan the target");
        std::fs::rename(&other, &target).expect("swap the replacement in");
        let after = plan(&target).expect("plan the swapped name");
        std::fs::remove_dir_all(&dir).expect("remove the scratch directory");
        assert_ne!(classified, after);
    }

    #[test]
    fn a_link_to_the_null_device_is_refused_not_written_through() {
        let dir = std::env::temp_dir().join(format!("sole-null-link-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create the scratch directory");
        let link = dir.join("null.pdf");
        std::os::unix::fs::symlink("/dev/null", &link).expect("link to the null device");
        let result = plan(&link);
        std::fs::remove_dir_all(&dir).expect("remove the scratch directory");
        assert!(matches!(result, Err(Error::OutputUnwritable { .. })));
    }
}
