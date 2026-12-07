use super::*;

fn run(source: &[(&str, &str)]) -> BTreeMap<String, String> {
    collect_host_env_vars(
        source
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string())),
    )
    .collect()
}

#[test]
fn normalize_env_name_canonicalizes_well_known() {
    assert_eq!(normalize_env_name("Path"), "PATH");
    assert_eq!(normalize_env_name("path"), "PATH");
    assert_eq!(normalize_env_name("PATH"), "PATH");
    assert_eq!(normalize_env_name("Home"), "HOME");
    assert_eq!(normalize_env_name("UserProfile"), "USERPROFILE");
    assert_eq!(normalize_env_name("Temp"), "TEMP");
    assert_eq!(normalize_env_name("Tmp"), "TMP");
    assert_eq!(normalize_env_name("TmpDir"), "TMPDIR");
}

#[test]
fn normalize_env_name_leaves_unknown_alone() {
    assert_eq!(normalize_env_name("FOO"), "FOO");
    assert_eq!(normalize_env_name("myVar"), "myVar");
    // Does not uppercase unknown names.
    assert_eq!(normalize_env_name("AppData"), "AppData");
}

#[test]
fn synthesizes_home_from_userprofile() {
    let vars = run(&[("UserProfile", r"C:\Users\reuben")]);
    assert_eq!(
        vars.get("HOME").map(String::as_str),
        Some(r"C:\Users\reuben")
    );
    assert_eq!(
        vars.get("USERPROFILE").map(String::as_str),
        Some(r"C:\Users\reuben")
    );
}

#[test]
fn synthesizes_home_from_homedrive_homepath_when_no_userprofile() {
    let vars = run(&[("HomeDrive", "C:"), ("HomePath", r"\Users\reuben")]);
    assert_eq!(
        vars.get("HOME").map(String::as_str),
        Some(r"C:\Users\reuben")
    );
}

#[test]
fn preserves_existing_home() {
    let vars = run(&[("HOME", "/already/set"), ("UserProfile", r"C:\Users\other")]);
    assert_eq!(vars.get("HOME").map(String::as_str), Some("/already/set"));
}

#[test]
fn copies_temp_to_tmpdir() {
    let vars = run(&[("Temp", r"C:\Windows\Temp")]);
    assert_eq!(
        vars.get("TMPDIR").map(String::as_str),
        Some(r"C:\Windows\Temp")
    );
}

#[test]
fn prefers_temp_over_tmp_for_tmpdir() {
    let vars = run(&[("TEMP", "one"), ("TMP", "two")]);
    assert_eq!(vars.get("TMPDIR").map(String::as_str), Some("one"));
}

#[test]
fn falls_back_to_tmp_when_no_temp() {
    let vars = run(&[("TMP", "two")]);
    assert_eq!(vars.get("TMPDIR").map(String::as_str), Some("two"));
}

#[test]
fn preserves_existing_tmpdir() {
    let vars = run(&[("TMPDIR", "original"), ("TEMP", "other")]);
    assert_eq!(vars.get("TMPDIR").map(String::as_str), Some("original"));
}

#[test]
fn deterministic_iteration_order() {
    // BTreeMap iteration order is determined by the sorted key order,
    // so the outputs must be identical across invocations regardless of
    // input ordering.
    let a = run(&[("Path", "first"), ("ZETA", "zz"), ("Alpha", "aa")]);
    let b = run(&[("ZETA", "zz"), ("Alpha", "aa"), ("Path", "first")]);
    let keys_a: Vec<_> = a.keys().collect();
    let keys_b: Vec<_> = b.keys().collect();
    assert_eq!(keys_a, keys_b);
}

#[test]
fn collision_last_write_wins() {
    // When two source names normalize to the same canonical key,
    // the later one should overwrite the earlier one (and it should not
    // panic).
    let vars = run(&[("Path", "first"), ("PATH", "second")]);
    assert_eq!(vars.get("PATH").map(String::as_str), Some("second"));
}
