use tvadb::home_safety::preferred_home;
#[test]
fn saved_home_is_selected_record_not_an_unselected_candidate() {
    let dump = "Preferred Activities User 0:\n  Non-Data Actions:\n      android.intent.action.MAIN:\n        971907 dev.remotif.launcher/com.gathin.tvhome.MainActivity\n         mMatch=0x100000 mAlways=true\n          Selected from:\n            com.google.android.apps.tv.launcherx/.home.HomeActivity\n            dev.remotif.launcher/com.gathin.tvhome.MainActivity\n          Action: \"android.intent.action.MAIN\"\n          Category: \"android.intent.category.HOME\"\n";
    assert_eq!(
        preferred_home(dump).unwrap().as_deref(),
        Some("dev.remotif.launcher/com.gathin.tvhome.MainActivity")
    );
}
#[test]
fn unknown_and_other_users_are_not_inferred_as_saved_home() {
    assert!(preferred_home("permission denied").is_err());
    assert!(preferred_home("Preferred Activities User 10:\n").is_err());
    assert_eq!(
        preferred_home("Preferred Activities User 0:\n").unwrap(),
        None
    );
}
#[test]
fn non_home_preferences_do_not_count() {
    assert_eq!(preferred_home("Preferred Activities User 0:\n        abc com.reader/.Main\n         mAlways=true\n          Action: \"android.intent.action.VIEW\"\n").unwrap(),None);
}
