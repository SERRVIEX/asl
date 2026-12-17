use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_library::{to_host, ForgeHandler, ForgeLibrary};
use crate::forge::forge_strings::ForgeStrings;

/// Path's externs: paths as text, forward slashes everywhere (a backslash read as one too).
impl ForgeLibrary {
    pub(crate) fn io_named(name: &str) -> Option<ForgeHandler> {
        let handler: ForgeHandler = match name {
            "System.IO.Path.join" => Self::path_join,
            "System.IO.Path.isAbsolute" => Self::path_is_absolute,
            "System.IO.Path.fileName" => Self::path_file_name,
            "System.IO.Path.extension" => Self::path_extension,
            "System.IO.Path.withoutExtension" => Self::path_without_extension,
            "System.IO.Path.directory" => Self::path_directory,
            "System.IO.Path.normalise" => Self::path_normalise,
            _ => return None,
        };
        Some(handler)
    }

    fn is_separator(c: char) -> bool {
        c == '/' || c == '\\'
    }

    // From the root (a slash or a backslash), or from a Windows drive: one letter, a colon, a separator ("C:a" is not:
    // it is relative to the drive's own current directory)
    pub(crate) fn is_absolute(path: &str) -> bool {
        let b = path.as_bytes();
        !b.is_empty()
            && (Self::is_separator(b[0] as char)
                || (b.len() >= 3 && (b[0] as char).is_ascii_alphabetic() && b[1] == b':' && Self::is_separator(b[2] as char)))
    }

    // How much of an absolute path is its root: "/" or a drive and its separator
    fn root_length(path: &str) -> usize {
        if !Self::is_absolute(path) {
            0
        } else if Self::is_separator(path.as_bytes()[0] as char) {
            1
        } else {
            3
        }
    }

    fn last_separator(path: &str) -> Option<usize> {
        path.rfind(['/', '\\'])
    }

    pub(crate) fn file_name(path: &str) -> &str {
        match Self::last_separator(path) {
            None => path,
            Some(at) => &path[at + 1..],
        }
    }

    // With its dot; a leading dot is not an extension (`.gitignore` is a name)
    pub(crate) fn extension(path: &str) -> &str {
        let name = Self::file_name(path);
        match name.rfind('.') {
            None | Some(0) => "",
            Some(dot) => &name[dot..],
        }
    }

    unsafe fn path_of(f: *mut u64, word: i32) -> String {
        to_host(ForgeStrings::span(Self::r#ref(f, word)))
    }

    // The right one when it is absolute or the left is empty, else the two with one separator between
    #[inline(never)]
    unsafe fn path_join(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let (left, right) = (Self::path_of(f, (*ip).b), Self::path_of(f, (*ip).c));
        if left.is_empty() || Self::is_absolute(&right) {
            return Self::answer(ip, f, Self::r#ref(f, (*ip).c) as u64);
        }

        if right.is_empty() {
            return Self::answer(ip, f, Self::r#ref(f, (*ip).b) as u64);
        }

        let joined = if left.ends_with(['/', '\\']) { left + &right } else { left + "/" + &right };
        Self::answer_str(ip, f, &joined)
    }

    // From the root, or from a Windows drive (a letter, a colon, a slash)
    #[inline(never)]
    unsafe fn path_is_absolute(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        Self::answer_bool(ip, f, Self::is_absolute(&Self::path_of(f, (*ip).b)))
    }

    // Everything after the last separator
    #[inline(never)]
    unsafe fn path_file_name(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let path = Self::path_of(f, (*ip).b);
        Self::answer_str(ip, f, Self::file_name(&path))
    }

    #[inline(never)]
    unsafe fn path_extension(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let path = Self::path_of(f, (*ip).b);
        Self::answer_str(ip, f, Self::extension(&path))
    }

    // The path with its extension taken off, where it is: `a/b.tar.gz` is `a/b.tar` (`Path.fileName` first for the name
    // alone)
    #[inline(never)]
    unsafe fn path_without_extension(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let path = Self::path_of(f, (*ip).b);
        let length = path.len() - Self::extension(&path).len();
        Self::answer_str(ip, f, &path[..length])
    }

    // Everything before the last separator: "" with none, "/" for one at the start
    #[inline(never)]
    unsafe fn path_directory(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        let path = Self::path_of(f, (*ip).b);
        match Self::last_separator(&path) {
            None => Self::answer_str(ip, f, ""),
            Some(0) => Self::answer_str(ip, f, "/"),
            Some(at) => Self::answer_str(ip, f, &path[..at]),
        }
    }

    // `a/./b/../c` is `a/c`: text only, never the disk. A `..` above the root has nowhere to go; one above a relative
    // path is kept, being part of the answer
    #[inline(never)]
    unsafe fn path_normalise(ip: *mut ForgeInstruction, f: *mut u64) -> *mut ForgeInstruction {
        if Self::r#ref(f, (*ip).b).is_null() {
            return Self::answer_str(ip, f, "");
        }

        let path = Self::path_of(f, (*ip).b).replace('\\', "/");
        let root = Self::root_length(&path);
        let absolute = root > 0;
        let mut parts: Vec<&str> = Vec::new();
        for piece in path[root..].split('/') {
            if piece.is_empty() || piece == "." {
                continue;
            }

            if piece == ".." {
                if !parts.is_empty() && *parts.last().unwrap() != ".." {
                    parts.pop();
                    continue;
                }

                if absolute {
                    continue;
                }
            }

            parts.push(piece);
        }

        let joined = parts.join("/");
        let answer = if absolute {
            path[..root].to_string() + &joined
        } else if joined.is_empty() {
            ".".to_string()
        } else {
            joined
        };
        Self::answer_str(ip, f, &answer)
    }
}
