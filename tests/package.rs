//! The crate follows the package rules.

const DIR: &str = env!("CARGO_MANIFEST_DIR");

#[test]
fn runtime_dependencies_follow_the_policy() {
    // `image` (and its `simd-adler32`) come through media-library, a named exception (D10).
    testing_for_rust_laravel::deps::assert_runtime_deps_allowed(DIR, &["sha3", "async-trait", "image", "simd-adler32"]);
}

#[test]
fn the_manifest_keeps_the_package_rules() {
    testing_for_rust_laravel::manifest::assert_manifest_conforms(DIR);
}

#[test]
fn every_language_has_the_same_lines() {
    testing_for_rust_laravel::lang::assert_locales_match(DIR, &["en", "sk"]);
}

#[test]
fn the_manager_reaches_every_action() {
    testing_for_rust_laravel::api::assert_manager_reaches_every_action(DIR, 15);
}

#[test]
fn the_goldens_carry_no_class_names() {
    let wire = testing_for_rust_laravel::goldens::json(DIR, "contract/wire.json");
    testing_for_rust_laravel::json::assert_no_class_names(&wire);
}
