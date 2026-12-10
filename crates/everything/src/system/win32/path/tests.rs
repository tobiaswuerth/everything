use std::path::Path;

use super::verbatim;

fn shown(path: &str) -> String {
    verbatim(Path::new(path)).display().to_string()
}

#[test]
fn absolute_paths_become_verbatim_once() {
    assert_eq!(shown(r"C:\Data"), r"\\?\C:\Data");
    assert_eq!(shown(r"C:\"), r"\\?\C:\");
    assert_eq!(shown("D:/a/b."), r"\\?\D:\a\b.");
    assert_eq!(shown(r"\\server\share\x"), r"\\?\UNC\server\share\x");
    assert_eq!(shown(r"\\.\C:\x"), r"\\?\C:\x");
    assert_eq!(shown(r"\\?\C:\x"), r"\\?\C:\x");
}
