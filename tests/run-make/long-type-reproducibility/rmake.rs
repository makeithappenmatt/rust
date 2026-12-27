// Long-type filenames must be reproducible across compiler invocations.
// See https://github.com/rust-lang/rust/issues/167197

use run_make_support::{filename_contains, rfs, rustc, shallow_find_files};

fn nested(ty: &str) -> String {
    format!("{}{ty}{}", "Option<".repeat(12), ">".repeat(12))
}

fn compile(found: &str) -> String {
    let expected = nested("u64");
    let found = nested(found);

    rfs::write(
        "lib.rs",
        format!(
            r#"#![crate_type = "lib"]
type A = {expected};
type B = {found};
pub fn f(x: B) -> A {{ x }}
"#
        ),
    );

    let stderr = rustc()
        .input("lib.rs")
        .emit("metadata")
        .output("out.rmeta")
        .arg("--diagnostic-width=60")
        .arg("--error-format=json")
        .run_fail()
        .assert_exit_code(1)
        .stderr_utf8();

    let files = shallow_find_files(".", |path| {
        filename_contains(path, ".long-type-")
            && stderr.contains(path.file_name().unwrap().to_str().unwrap())
    });

    assert_eq!(files.len(), 1);

    let contents = rfs::read_to_string(&files[0]);
    assert_eq!(contents.lines().collect::<Vec<_>>(), [expected.as_str(), found.as_str()]);

    stderr
}

fn projection_ambiguity_preserves_long_type_collection() {
    rfs::write(
        "projection.rs",
        r#"
trait Test<Rhs = Self> {
    type Output;
    fn test(self, rhs: Rhs) -> Self::Output;
}
impl Test<u32> for u64 {
    type Output = u64;
    fn test(self, _: u32) -> u64 { self }
}
impl Test<u64> for u64 {
    type Output = u64;
    fn test(self, _: u64) -> u64 { self }
}
fn get<T>(_x: &*const *const *const *const *const *const *const *const *const *const T) -> T {
    todo!()
}
fn make<T>() -> T { todo!() }
fn main() {
    let x: u64 = 1;
    let f = |y| x.test(get(&y));
    f(make());
}
"#,
    );
    let stderr = rustc()
        .input("projection.rs")
        .arg("--edition=2024")
        .arg("--diagnostic-width=60")
        .run_fail()
        .assert_exit_code(1)
        .stderr_utf8();
    let e0284 = stderr.split("error[E0283]").next().expect("stderr contains E0284 before E0283");
    assert!(
        e0284.contains("error[E0284]: type annotations needed for `*const *const *const *const _`"),
        "expected E0284 to show the shortened closure parameter type:\n{stderr}"
    );
    assert!(
        e0284.contains("the full name for the type has been written to"),
        "E0284 lost the long-type collection collected by emit_inference_failure_err:\n{stderr}"
    );
}

#[cfg(unix)]
fn long_type_file_mode_is_preserved() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let expected = nested("u64");
    let found = nested("u16");
    rfs::write(
        "preserve_mode.rs",
        format!(
            r#"#![crate_type = "lib"]
type A = {expected};
type B = {found};
pub fn f(x: B) -> A {{ x }}
"#
        ),
    );
    let compile_once = || {
        rustc()
            .input("preserve_mode.rs")
            .emit("metadata")
            .output("preserve_mode.rmeta")
            .arg("--diagnostic-width=60")
            .run_fail()
            .assert_exit_code(1);
    };
    compile_once();
    let files = shallow_find_files(".", |path| filename_contains(path, "preserve_mode.long-type-"));
    assert_eq!(files.len(), 1);
    let path = &files[0];
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    compile_once();
    let mode = fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "replacing a long-type file must preserve existing permissions");
}

fn main() {
    let first = compile("u16");
    assert_eq!(first, compile("u16"));

    // Changing the found type preserves the primary span and error code.
    // The referenced file must not contain types from previous compilations.
    compile("u32");

    assert_eq!(first, compile("u16"));

    projection_ambiguity_preserves_long_type_collection();
    #[cfg(unix)]
    long_type_file_mode_is_preserved();
}
