#![cfg(not(windows))]

use haetty_proto::paths::osc7_folder;

#[test]
fn the_cases_of_the_original_test_off_windows() {
    for (report, want) in [
        ("file://host/C:/Users/u/proj", "/C:/Users/u/proj"),
        ("file://host/c:/", "/c:/"),
        ("file:///D:/w%20x", "/D:/w x"),
        ("file://host/C:", "/C:"),
        ("file://host/home/u/my%20dir/%ED%95%9C", "/home/u/my dir/한"),
        ("file://host/home/u/proj", "/home/u/proj"),
        ("file://host/Cx:/a", "/Cx:/a"),
        ("file://host/C:x", "/C:x"),
        ("file://host/a%2", "/a%2"),
        ("file://host/a%zz/%FF", "/a%zz/%FF"),
        ("file://host", "host"),
        ("/plain/path", "/plain/path"),
        (r"C:\plain", r"C:\plain"),
    ] {
        assert_eq!(osc7_folder(report), want, "{report}");
    }
}

#[test]
fn hidden_cases_off_windows() {
    for (report, want) in [
        ("file://h/a%41b", "/aAb"),
        ("file://h/%E2%9C%93", "/✓"),
        ("file://h/x%2Fy", "/x/y"),
        ("file://h/a%20%20b/", "/a  b/"),
        ("file://h/%", "/%"),
        ("file://h/a%2G", "/a%2G"),
        ("file:///", "/"),
        ("file://h/C%3A/x", "/C:/x"),
        ("relative/x", "relative/x"),
        ("file://h/%C3%28", "/%C3%28"),
        ("file://h/E:", "/E:"),
    ] {
        assert_eq!(osc7_folder(report), want, "{report}");
    }
}
